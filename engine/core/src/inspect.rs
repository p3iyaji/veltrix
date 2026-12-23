//! Server inspection (Deployment Spec §4; FR-19 rule 1; E26-01, owner decisions 2026-12-23).
//!
//! - **Read-only.** A `server.inspect` job logs in with the server's key and runs one read
//!   action per area ([`AREAS`]): fixed scripts that run each command through a `run` helper
//!   marking its output and exit status, and always exit 0, so a missing tool is a fact
//!   (`absent`), not a failure. `sudo -n` is used only where a fact needs it (port owners,
//!   firewall, `sshd -T`, Docker for a user outside the `docker` group) and only when it works
//!   without a password; otherwise those facts are **Unknown**, never assumed.
//! - **Facts** ([`facts`]) are JSON by area; a fact that couldn't be read is `null` and listed
//!   in `unknown` with the reason.
//! - **Verdicts** ([`verdicts`]) per prerequisite, as the owner set them (2026-12-23): Passed,
//!   Failed, Warning or Unknown.
//! - **`inspection_hash`**: SHA-256 of the canonical facts change plans depend on ([`plan_facts`]:
//!   not free space, memory, the clock or the kernel, which change on their own).
//! - **Reports** go to `inspection_reports`; the last 10 per server are kept.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::audit::{self, AuditEvent};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::joblogs::Stream;
use crate::jobs::{JobContext, JobFuture, JobRunner, Resource, Submission};

pub const KIND: &str = "server.inspect";
/// Reports kept per server.
pub const KEEP: i64 = 10;

/// Each area script starts with a helper that runs a command, marking its name, output and exit
/// status (stderr dropped: inspection reads output only).
macro_rules! with_run {
    ($body:literal) => {
        concat!(
            "run() { n=$1; shift; printf '### %s\\n' \"$n\"; \"$@\" 2>/dev/null; e=$?; printf '\\n### %s exit %s\\n' \"$n\" \"$e\"; }; ",
            $body
        )
    };
}

/// The areas, in order, with whether they need sudo for their full facts.
pub const AREAS: &[(&str, bool)] = &[
    ("inspect.system", false),
    ("inspect.time", false),
    ("inspect.users", false),
    ("inspect.docker", true),
    ("inspect.ports", true),
    ("inspect.services", false),
    ("inspect.firewall", true),
    ("inspect.security", true),
    ("inspect.php", false),
    ("inspect.veltrix", false),
];

pub const SYSTEM: &str = with_run!(
    "run os_release cat /etc/os-release; run arch uname -m; run kernel uname -r; \
    run cpus nproc; run meminfo cat /proc/meminfo; run df_root df -B1 -P /; run df_srv df -B1 -P /srv; exit 0"
);
pub const TIME: &str = with_run!("run ntp timedatectl show -p NTPSynchronized --value; exit 0");
pub const USERS: &str = with_run!(
    "run user id -un; run groups id -Gn; run veltrix getent passwd veltrix; run sudo_n sudo -n true; exit 0"
);
pub const DOCKER: &str = with_run!(
    "run version docker version --format '{{.Server.Version}} {{.Server.APIVersion}}'; \
    run compose docker compose version --short; \
    run info docker info --format '{{.DockerRootDir}}|{{json .SecurityOptions}}'; \
    run edge docker network inspect veltrix-edge --format '{{.Name}}'; \
    d=$(docker info --format '{{.DockerRootDir}}' 2>/dev/null); if [ -n \"$d\" ]; then run df_data df -B1 -P -- \"$d\"; fi; exit 0"
);
pub const PORTS: &str = with_run!("run ss ss -ltnpH; exit 0");
pub const SERVICES: &str = with_run!(
    "for s in nginx apache2 httpd caddy mysql mariadb postgresql redis-server redis; do \
    run \"svc_$s\" systemctl is-active \"$s\"; done; run nginx_sites ls -1 /etc/nginx/sites-enabled; exit 0"
);
pub const FIREWALL: &str = with_run!(
    "run ufw ufw status; run firewalld firewall-cmd --state; run firewalld_ports firewall-cmd --list-ports; \
    run firewalld_services firewall-cmd --list-services; exit 0"
);
pub const SECURITY: &str = with_run!("run selinux getenforce; run sshd sshd -T; exit 0");
pub const PHP: &str = with_run!("run php_v php -v; run php_m php -m; exit 0");
pub const VELTRIX: &str = with_run!(
    "run apps ls -1 /srv/veltrix; run states sh -c 'ls -1 /srv/veltrix/*/state.json'; exit 0"
);

/// One command's output and exit status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub out: String,
    pub exit: i32,
}

impl Section {
    pub fn ok(&self) -> bool {
        self.exit == 0
    }
    /// The command isn't installed (the shell's 127, or 126 not executable).
    pub fn absent(&self) -> bool {
        self.exit == 127 || self.exit == 126
    }
}

/// Splits an area's output into its commands' sections.
pub fn sections(text: &str) -> HashMap<String, Section> {
    let mut out = HashMap::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    for line in text.split('\n') {
        if let Some(rest) = line.strip_prefix("### ") {
            if let Some((name, code)) = rest.rsplit_once(" exit ")
                && let Some((n, lines)) = current.take()
                && n == name
            {
                let mut body = lines.join("\n");
                while body.ends_with('\n') {
                    body.pop();
                }
                out.insert(
                    n,
                    Section {
                        out: body,
                        exit: code.trim().parse().unwrap_or(-1),
                    },
                );
                continue;
            }
            current = Some((rest.to_owned(), Vec::new()));
            continue;
        }
        if let Some((_, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    out
}

/// What was read for each area: its sections, and whether it ran with sudo.
#[derive(Debug, Clone, Default)]
pub struct Raw {
    pub areas: HashMap<String, (HashMap<String, Section>, bool)>,
}

impl Raw {
    fn get(&self, area: &str, name: &str) -> Option<&Section> {
        self.areas.get(area).and_then(|(s, _)| s.get(name))
    }
    fn sudo(&self, area: &str) -> bool {
        self.areas.get(area).is_some_and(|(_, s)| *s)
    }
}

fn kv(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| {
            (
                k.trim().to_owned(),
                v.trim().trim_matches('"').trim_matches('\'').to_owned(),
            )
        })
        .collect()
}

/// `df -B1 -P` output: `{total, free}` in bytes.
fn df(s: Option<&Section>) -> Value {
    let Some(s) = s.filter(|s| s.ok()) else {
        return Value::Null;
    };
    s.out
        .lines()
        .nth(1)
        .and_then(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            Some(json!({ "total": f.get(1)?.parse::<u64>().ok()?, "free": f.get(3)?.parse::<u64>().ok()? }))
        })
        .unwrap_or(Value::Null)
}

/// `systemctl is-active` as `active` / `inactive`, `null` when it can't tell (no systemd).
fn service(s: Option<&Section>) -> Value {
    match s {
        Some(s) if s.out.trim() == "active" => json!("active"),
        // 3: inactive; 4: no such unit.
        Some(s) if !s.absent() && (s.exit == 3 || s.exit == 4 || s.out.trim() == "inactive") => {
            json!("inactive")
        }
        _ => Value::Null,
    }
}

/// Listeners on `port` from `ss -ltn[p]H`: `{in_use, process}`; the process only with sudo.
fn port(ss: Option<&Section>, port: u16, with_sudo: bool) -> Value {
    let Some(ss) = ss.filter(|s| s.ok()) else {
        return Value::Null;
    };
    let suffix = format!(":{port}");
    let line = ss.out.lines().find(|l| {
        l.split_whitespace()
            .nth(3)
            .is_some_and(|a| a.ends_with(&suffix))
    });
    match line {
        None => json!({ "in_use": false, "process": null }),
        Some(l) => {
            let process = with_sudo
                .then(|| {
                    l.split("users:((\"")
                        .nth(1)
                        .and_then(|r| r.split('"').next())
                })
                .flatten()
                .map(str::to_owned);
            json!({ "in_use": true, "process": process })
        }
    }
}

/// Builds the facts from what was read (see the module docs).
pub fn facts(raw: &Raw) -> Value {
    let mut unknown: Vec<Value> = Vec::new();
    let mut miss = |fact: &str, why: &str| unknown.push(json!({ "fact": fact, "reason": why }));

    // System.
    let os = raw
        .get("inspect.system", "os_release")
        .filter(|s| s.ok())
        .map(|s| kv(&s.out))
        .unwrap_or_default();
    let mem = raw
        .get("inspect.system", "meminfo")
        .filter(|s| s.ok())
        .map(|s| {
            let v: HashMap<String, u64> = s
                .out
                .lines()
                .filter_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    Some((
                        k.to_owned(),
                        v.split_whitespace().next()?.parse::<u64>().ok()? * 1024,
                    ))
                })
                .collect();
            v
        });
    let text = |area: &str, n: &str| {
        raw.get(area, n)
            .filter(|s| s.ok())
            .map(|s| s.out.trim().to_owned())
    };
    let system = json!({
        "os_id": os.get("ID"),
        "os_version": os.get("VERSION_ID"),
        "os_name": os.get("PRETTY_NAME"),
        "kernel": text("inspect.system", "kernel"),
        "arch": text("inspect.system", "arch").and_then(|a| crate::servers::arch(&a).map(str::to_owned)),
        "cpus": text("inspect.system", "cpus").and_then(|c| c.parse::<u64>().ok()),
        "memory_bytes": mem.as_ref().and_then(|m| m.get("MemTotal").copied()),
        "swap_bytes": mem.as_ref().and_then(|m| m.get("SwapTotal").copied()),
        "disk": { "/": df(raw.get("inspect.system", "df_root")), "/srv": df(raw.get("inspect.system", "df_srv")) },
    });

    // Time.
    let synced = match raw.get("inspect.time", "ntp") {
        Some(s) if s.ok() && s.out.trim() == "yes" => json!(true),
        Some(s) if s.ok() && s.out.trim() == "no" => json!(false),
        _ => {
            miss("time.synced", "timedatectl isn't available");
            Value::Null
        }
    };

    // Users.
    let users = json!({
        "user": text("inspect.users", "user"),
        "groups": text("inspect.users", "groups").map(|g| g.split_whitespace().map(str::to_owned).collect::<Vec<_>>()),
        "veltrix_user": raw.get("inspect.users", "veltrix").map(|s| s.ok()),
        "sudo_passwordless": raw.get("inspect.users", "sudo_n").map(|s| s.ok()),
    });

    // Docker.
    let version = raw.get("inspect.docker", "version");
    let docker_sudo = raw.sudo("inspect.docker");
    let installed = match version {
        Some(s) if s.ok() => json!(true),
        Some(s) if s.absent() => json!(false),
        _ => {
            miss(
                "docker",
                if docker_sudo {
                    "docker didn't answer"
                } else {
                    "docker needs the docker group or sudo"
                },
            );
            Value::Null
        }
    };
    let (dv, api) = version
        .filter(|s| s.ok())
        .and_then(|s| {
            s.out
                .split_once(' ')
                .map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned()))
        })
        .unzip();
    let info = text("inspect.docker", "info");
    let (data_root, security) = info.as_deref().and_then(|i| i.split_once('|')).unzip();
    let docker = json!({
        "installed": installed,
        "version": dv,
        "api_version": api,
        "compose": text("inspect.docker", "compose"),
        "data_root": data_root,
        "rootless": security.map(|s| s.contains("rootless")),
        "edge_network": raw.get("inspect.docker", "edge").filter(|s| !s.absent() && installed == json!(true)).map(|s| s.ok()),
        "data_root_disk": df(raw.get("inspect.docker", "df_data")),
    });

    // Ports.
    let ports_sudo = raw.sudo("inspect.ports");
    let ss = raw.get("inspect.ports", "ss");
    let ports = json!({ "80": port(ss, 80, ports_sudo), "443": port(ss, 443, ports_sudo) });
    if ss.is_none_or(|s| !s.ok()) {
        miss("ports", "ss isn't available");
    } else if !ports_sudo {
        miss(
            "ports.process",
            "naming the process holding a port needs sudo",
        );
    }

    // Web servers and databases.
    let svc = |n: &str| service(raw.get("inspect.services", &format!("svc_{n}")));
    let either = |a: Value, b: Value| {
        if a == json!("active") || b == json!("active") {
            json!("active")
        } else if a.is_null() && b.is_null() {
            Value::Null
        } else {
            json!("inactive")
        }
    };
    let web = json!({
        "nginx": svc("nginx"),
        "apache": either(svc("apache2"), svc("httpd")),
        "caddy": svc("caddy"),
        "nginx_sites": text("inspect.services", "nginx_sites").map(|s| s.lines().map(str::to_owned).collect::<Vec<_>>()),
    });
    let databases = json!({
        "mysql": svc("mysql"),
        "mariadb": svc("mariadb"),
        "postgresql": svc("postgresql"),
        "redis": either(svc("redis-server"), svc("redis")),
    });
    if raw
        .get("inspect.services", "svc_nginx")
        .is_none_or(|s| service(Some(s)).is_null())
    {
        miss(
            "services",
            "systemd isn't running, so services can't be checked",
        );
    }

    // Firewall.
    let fw_sudo = raw.sudo("inspect.firewall");
    let ufw = match raw.get("inspect.firewall", "ufw") {
        Some(s) if s.ok() && s.out.contains("Status: active") => json!("active"),
        Some(s) if s.ok() && s.out.contains("Status: inactive") => json!("inactive"),
        Some(s) if s.absent() => json!("absent"),
        _ => {
            if !fw_sudo {
                miss("firewall.ufw", "ufw status needs sudo");
            }
            Value::Null
        }
    };
    let firewalld = match raw.get("inspect.firewall", "firewalld") {
        Some(s) if s.absent() => json!("absent"),
        Some(s) if s.out.trim() == "running" => json!("running"),
        Some(s) if s.out.trim() == "not running" => json!("not running"),
        _ => Value::Null,
    };
    let mut open: Vec<String> = Vec::new();
    if let Some(s) = raw.get("inspect.firewall", "ufw").filter(|s| s.ok()) {
        for l in s.out.lines().skip_while(|l| !l.starts_with("--")).skip(1) {
            if let Some(p) = l.split_whitespace().next()
                && l.contains("ALLOW")
            {
                open.push(p.to_owned());
            }
        }
    }
    if let Some(s) = raw
        .get("inspect.firewall", "firewalld_ports")
        .filter(|s| s.ok())
    {
        open.extend(s.out.split_whitespace().map(str::to_owned));
    }
    if let Some(s) = raw
        .get("inspect.firewall", "firewalld_services")
        .filter(|s| s.ok())
    {
        open.extend(s.out.split_whitespace().map(str::to_owned));
    }
    let firewall = json!({ "ufw": ufw, "firewalld": firewalld, "open": open });

    // Security.
    let sshd = raw
        .get("inspect.security", "sshd")
        .filter(|s| s.ok())
        .map(|s| {
            s.out
                .lines()
                .filter_map(|l| l.split_once(' '))
                .map(|(k, v)| (k.to_owned(), v.trim().to_owned()))
                .collect::<HashMap<_, _>>()
        });
    if sshd.is_none() {
        miss("security.sshd", "sshd -T needs sudo");
    }
    let security = json!({
        "selinux": text("inspect.security", "selinux"),
        "ssh_root_login": sshd.as_ref().and_then(|m| m.get("permitrootlogin").cloned()),
        "ssh_password_auth": sshd.as_ref().and_then(|m| m.get("passwordauthentication").cloned()),
    });

    // PHP and VELTRIX's own state.
    let php = json!({
        "version": text("inspect.php", "php_v").and_then(|v| v.split_whitespace().nth(1).map(str::to_owned)),
        "extensions": text("inspect.php", "php_m").map(|m| m.lines().filter(|l| !l.is_empty() && !l.starts_with('[')).map(str::to_owned).collect::<Vec<_>>()),
    });
    let veltrix = json!({
        "apps": raw.get("inspect.veltrix", "apps").map(|s| if s.ok() { s.out.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect::<Vec<_>>() } else { Vec::new() }),
        "states": text("inspect.veltrix", "states").map(|s| s.lines().map(str::to_owned).collect::<Vec<_>>()).unwrap_or_default(),
    });

    json!({
        "system": system, "time": { "synced": synced }, "users": users, "docker": docker, "ports": ports,
        "web": web, "databases": databases, "firewall": firewall, "security": security, "php": php,
        "veltrix": veltrix, "unknown": unknown,
    })
}

/// The facts change plans depend on (see the module docs).
pub fn plan_facts(f: &Value) -> Value {
    json!({
        "os_id": f["system"]["os_id"], "os_version": f["system"]["os_version"], "arch": f["system"]["arch"],
        "veltrix_user": f["users"]["veltrix_user"], "sudo": f["users"]["sudo_passwordless"],
        "docker": {
            "installed": f["docker"]["installed"], "version": f["docker"]["version"], "compose": f["docker"]["compose"],
            "rootless": f["docker"]["rootless"], "edge_network": f["docker"]["edge_network"],
        },
        "ports": f["ports"], "web": f["web"], "databases": f["databases"],
        "firewall": { "ufw": f["firewall"]["ufw"], "firewalld": f["firewall"]["firewalld"], "open": f["firewall"]["open"] },
        "security": f["security"], "php": f["php"]["version"], "apps": f["veltrix"]["apps"],
    })
}

/// The SHA-256 of the canonical [`plan_facts`].
pub fn inspection_hash(f: &Value) -> String {
    crate::approvals::binding_hash(&plan_facts(f))
}

const GIB: u64 = 1024 * 1024 * 1024;

fn verdict(id: &str, v: &str, detail: impl Into<String>) -> Value {
    json!({ "id": id, "verdict": v, "detail": detail.into() })
}

/// The verdicts (owner decisions 2026-12-23; see the module docs).
pub fn verdicts(f: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    // OS.
    let (id, version) = (
        f["system"]["os_id"].as_str(),
        f["system"]["os_version"].as_str().unwrap_or(""),
    );
    let supported: &[(&str, &[&str])] = &[
        ("ubuntu", &["22.04", "24.04"]),
        ("debian", &["12", "13"]),
        ("almalinux", &["9", "10"]),
    ];
    let major = |v: &str| v.split('.').next().unwrap_or(v).to_owned();
    out.push(match id {
        None => verdict("os", "unknown", "The operating system couldn't be read."),
        Some(id) => match supported.iter().find(|(d, _)| *d == id) {
            Some((_, versions))
                if versions
                    .iter()
                    .any(|v| *v == version || (id != "ubuntu" && major(v) == major(version))) =>
            {
                verdict("os", "passed", format!("{id} {version} is supported."))
            }
            Some((_, versions)) => verdict(
                "os",
                "warning",
                format!(
                    "{id} {version} isn't one of the tested versions ({}).",
                    versions.join(", ")
                ),
            ),
            None => verdict(
                "os",
                "failed",
                format!("{id} {version} isn't supported; use Ubuntu, Debian or AlmaLinux."),
            ),
        },
    });
    // Architecture.
    out.push(match f["system"]["arch"].as_str() {
        Some(a) => verdict("arch", "passed", format!("{a} is supported.")),
        None => verdict(
            "arch",
            "unknown",
            "The architecture isn't x86_64 or arm64, or couldn't be read.",
        ),
    });
    // Memory.
    out.push(match f["system"]["memory_bytes"].as_u64() {
        Some(m) if m >= 2 * GIB => verdict(
            "memory",
            "passed",
            format!("{:.1} GiB of memory.", m as f64 / GIB as f64),
        ),
        Some(m) if m >= GIB => verdict(
            "memory",
            "warning",
            format!(
                "{:.1} GiB of memory; 2 GiB or more is recommended.",
                m as f64 / GIB as f64
            ),
        ),
        Some(m) => verdict(
            "memory",
            "failed",
            format!(
                "{:.1} GiB of memory; at least 1 GiB is needed.",
                m as f64 / GIB as f64
            ),
        ),
        None => verdict("memory", "unknown", "Memory couldn't be read."),
    });
    // Disk.
    let disk = |id: &str, where_: &str, d: &Value| match d["free"].as_u64() {
        Some(b) if b >= 10 * GIB => verdict(
            id,
            "passed",
            format!("{:.1} GiB free on {where_}.", b as f64 / GIB as f64),
        ),
        Some(b) if b >= 5 * GIB => verdict(
            id,
            "warning",
            format!(
                "{:.1} GiB free on {where_}; 10 GiB or more is recommended.",
                b as f64 / GIB as f64
            ),
        ),
        Some(b) => verdict(
            id,
            "failed",
            format!(
                "{:.1} GiB free on {where_}; at least 5 GiB is needed.",
                b as f64 / GIB as f64
            ),
        ),
        None => verdict(
            id,
            "unknown",
            format!("Free space on {where_} couldn't be read."),
        ),
    };
    out.push(disk("disk_root", "/", &f["system"]["disk"]["/"]));
    if f["docker"]["installed"] == json!(true) {
        out.push(disk(
            "disk_docker",
            "Docker's data folder",
            &f["docker"]["data_root_disk"],
        ));
    }
    // Docker.
    out.push(match (&f["docker"]["installed"], f["docker"]["version"].as_str(), f["docker"]["compose"].as_str()) {
        (Value::Bool(false), _, _) => verdict("docker", "failed", "Docker isn't installed; the Docker host plan installs it."),
        (Value::Bool(true), Some(v), compose) => {
            let major: u32 = v.split('.').next().and_then(|m| m.parse().ok()).unwrap_or(0);
            match (major >= 24, compose) {
                (true, Some(c)) => verdict("docker", "passed", format!("Docker {v} with Compose {c}.")),
                (true, None) => verdict("docker", "failed", format!("Docker {v} has no Compose plugin; the Docker host plan installs it.")),
                (false, _) => verdict("docker", "failed", format!("Docker {v} is older than 24; the Docker host plan updates it.")),
            }
        }
        _ => verdict("docker", "unknown", "Docker couldn't be checked: the user isn't in the docker group and sudo needs a password."),
    });
    // Ports.
    for p in ["80", "443"] {
        let v = &f["ports"][p];
        out.push(match (v["in_use"].as_bool(), v["process"].as_str()) {
            (None, _) => verdict(
                &format!("port_{p}"),
                "unknown",
                format!("Port {p} couldn't be checked."),
            ),
            (Some(false), _) => {
                verdict(&format!("port_{p}"), "passed", format!("Port {p} is free."))
            }
            (Some(true), Some("docker-proxy")) if f["docker"]["edge_network"] == json!(true) => {
                verdict(
                    &format!("port_{p}"),
                    "passed",
                    format!("Port {p} is held by VELTRIX's edge proxy."),
                )
            }
            (Some(true), Some(proc_)) => verdict(
                &format!("port_{p}"),
                "failed",
                format!("Port {p} is held by {proc_}; a takeover plan comes later."),
            ),
            (Some(true), None) => verdict(
                &format!("port_{p}"),
                "unknown",
                format!("Port {p} is in use; naming what holds it needs sudo."),
            ),
        });
    }
    // Clock.
    out.push(match f["time"]["synced"].as_bool() {
        Some(true) => verdict("clock", "passed", "The clock is synchronised."),
        Some(false) => verdict(
            "clock",
            "warning",
            "The clock isn't synchronised; certificates and logs can go wrong.",
        ),
        None => verdict(
            "clock",
            "unknown",
            "Clock synchronisation couldn't be checked.",
        ),
    });
    // The veltrix user and sudo.
    out.push(match f["users"]["veltrix_user"].as_bool() {
        Some(true) => verdict("veltrix_user", "passed", "The veltrix user exists."),
        Some(false) => verdict(
            "veltrix_user",
            "warning",
            "There's no veltrix user yet; the bootstrap plan creates it.",
        ),
        None => verdict(
            "veltrix_user",
            "unknown",
            "The veltrix user couldn't be checked.",
        ),
    });
    out.push(match f["users"]["sudo_passwordless"].as_bool() {
        Some(true) => verdict("sudo", "passed", "sudo works without a password."),
        _ => verdict(
            "sudo",
            "unknown",
            "sudo needs a password, so some facts are unknown; change plans will ask for it.",
        ),
    });
    // Firewall.
    let active =
        f["firewall"]["ufw"] == json!("active") || f["firewall"]["firewalld"] == json!("running");
    let open: Vec<&str> = f["firewall"]["open"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let allows = |p: &str, name: &str| {
        open.iter()
            .any(|o| o.split('/').next() == Some(p) || *o == name || o.contains(&format!("{p}/")))
    };
    out.push(if active && !(allows("80", "http") && allows("443", "https")) {
        verdict("firewall", "warning", "A firewall is active and doesn't allow ports 80 and 443 yet; the edge proxy plan opens them.")
    } else if active {
        verdict("firewall", "passed", "The firewall allows ports 80 and 443.")
    } else if f["firewall"]["ufw"].is_null() || f["firewall"]["firewalld"].is_null() {
        // One of them couldn't be read (ufw needs sudo), so it may be active.
        verdict("firewall", "unknown", "The firewall couldn't be checked.")
    } else {
        verdict("firewall", "passed", "No host firewall is active.")
    });
    out
}

/// What [`run`] produces.
#[derive(Debug, Clone)]
pub struct Report {
    pub id: [u8; 16],
    pub facts: Value,
    pub hash: String,
    pub verdicts: Vec<Value>,
}

impl Report {
    pub fn json(&self, created_at: &str) -> Value {
        json!({
            "report_id": uuid_string(&self.id),
            "inspection_hash": self.hash,
            "facts": self.facts,
            "verdicts": self.verdicts,
            "created_at": created_at,
        })
    }
}

/// Reads every area over `conn`. Areas that need sudo use it only when the users area showed
/// `sudo -n` works. `on_area(i, area)` reports progress.
pub async fn read(
    conn: &crate::ssh::Connection,
    log: Option<crate::remote::LogSink>,
    mut on_area: impl FnMut(usize, &str),
    token: &crate::cancel::CancelToken,
) -> Result<Raw, RpcError> {
    let mut ctx = crate::remote::Context::new(Vec::new());
    ctx.log = log;
    let mut raw = Raw::default();
    let mut passwordless = false;
    for (i, (area, needs_sudo)) in AREAS.iter().enumerate() {
        if token.reason().is_some() {
            return Err(RpcError::veltrix(
                "JOB_CANCELLED",
                "the inspection was cancelled",
                json!({}),
            ));
        }
        on_area(i, area);
        let sudo = *needs_sudo && passwordless;
        ctx.passwordless_sudo = Some(passwordless);
        let out = crate::remote::run(conn, &mut ctx, area, &Map::new(), sudo, None).await?;
        let s = sections(&String::from_utf8_lossy(&out.stdout));
        if *area == "inspect.users" {
            passwordless = s.get("sudo_n").is_some_and(Section::ok);
        }
        raw.areas.insert((*area).to_owned(), (s, sudo));
    }
    Ok(raw)
}

/// Stores `facts` as `server`'s newest report (keeping the last [`KEEP`]); audited.
pub async fn store(
    db: &Database,
    server: [u8; 16],
    job: Option<[u8; 16]>,
    facts: Value,
) -> Result<Report, RpcError> {
    let id = crate::ipc::secret::uuid_v7_bytes()
        .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
    let report = Report {
        id,
        hash: inspection_hash(&facts),
        verdicts: verdicts(&facts),
        facts,
    };
    let r = report.clone();
    db.write(move |tx| {
        tx.execute(
            "INSERT INTO inspection_reports (id, server_id, job_id, scope, facts, inspection_hash, verdicts, created_at)
             VALUES (?1, ?2, ?3, 'full', ?4, ?5, ?6, ?7)",
            rusqlite::params![
                r.id.as_slice(), server.as_slice(), job.map(|j| j.to_vec()), r.facts.to_string(), r.hash,
                Value::Array(r.verdicts.clone()).to_string(), crate::approvals::now()
            ],
        )?;
        tx.execute(
            "DELETE FROM inspection_reports WHERE server_id = ?1 AND id NOT IN
               (SELECT id FROM inspection_reports WHERE server_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT ?2)",
            rusqlite::params![server.as_slice(), KEEP],
        )?;
        let summary: HashMap<&str, usize> = r.verdicts.iter().fold(HashMap::new(), |mut m, v| {
            *m.entry(v["verdict"].as_str().unwrap_or("unknown")).or_default() += 1;
            m
        });
        let mut event = AuditEvent::new("server.inspect", json!({ "inspection_hash": r.hash, "verdicts": summary }));
        event.subject_type = Some("server".into());
        event.subject_id = Some(server);
        audit::record(tx, &event).map(drop)
    })
    .await
    .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?;
    Ok(report)
}

/// `server.inspection.get {server_id}`: the newest report, or `null`.
pub async fn latest(db: &Database, server: [u8; 16]) -> Result<Value, RpcError> {
    let row: Option<(Vec<u8>, String, String, String, String)> = db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT id, facts, inspection_hash, verdicts, created_at FROM inspection_reports
                  WHERE server_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                [server.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()
        })
        .await
        .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?;
    Ok(
        json!({ "report": row.map(|(id, facts, hash, verdicts, at)| json!({
        "report_id": uuid_string(&<[u8; 16]>::try_from(id).unwrap_or([0; 16])),
        "inspection_hash": hash,
        "facts": serde_json::from_str::<Value>(&facts).unwrap_or(Value::Null),
        "verdicts": serde_json::from_str::<Value>(&verdicts).unwrap_or(Value::Null),
        "created_at": at,
    })) }),
    )
}

/// Runs `server.inspect` jobs.
pub struct InspectRunner {
    pub database: Arc<Database>,
    pub vault: Arc<crate::vault::VaultState>,
}

impl std::fmt::Debug for InspectRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("InspectRunner")
    }
}

/// A `server.inspect` job for `server`.
pub fn submission(server: [u8; 16], id: [u8; 16]) -> Submission {
    let mut input = Map::new();
    input.insert("server_id".into(), json!(uuid_string(&server)));
    Submission::new(id, KIND, input)
}

fn server_of(input: &Map<String, Value>) -> Option<[u8; 16]> {
    input
        .get("server_id")
        .and_then(Value::as_str)
        .and_then(crate::ipc::secret::parse_uuid)
}

impl JobRunner for InspectRunner {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn resources(&self, job: &Submission) -> Vec<Resource> {
        server_of(&job.input)
            .map(Resource::SshConnections)
            .into_iter()
            .collect()
    }

    fn timeout(&self) -> Duration {
        Duration::from_secs(5 * 60)
    }

    fn run(&self, ctx: JobContext) -> JobFuture {
        let (db, vault) = (Arc::clone(&self.database), Arc::clone(&self.vault));
        Box::pin(async move {
            let id = server_of(&ctx.input).ok_or_else(|| {
                RpcError::veltrix(
                    "ENGINE_INTERNAL",
                    "an inspection needs its server",
                    json!({}),
                )
            })?;
            let log = |stream: Stream, line: &str| ctx.log(stream, None, line);
            let report = inspect(
                &db,
                &vault,
                id,
                Some(ctx.id),
                &log,
                |i, area| ctx.progress(json!({ "step": i + 1, "of": AREAS.len(), "area": area })),
                &ctx.token,
            )
            .await?;
            let counts = report.verdicts.iter().fold(Map::new(), |mut m, v| {
                let k = v["verdict"].as_str().unwrap_or("unknown").to_owned();
                let n = m.get(&k).and_then(Value::as_u64).unwrap_or(0) + 1;
                m.insert(k, json!(n));
                m
            });
            Ok(
                json!({ "report_id": uuid_string(&report.id), "inspection_hash": report.hash, "verdicts": counts }),
            )
        })
    }
}

/// Inspects server `id` with its key over its pinned host key, logging through `log` and
/// reporting each area through `on_area`, and stores the report (the job's work).
pub async fn inspect(
    db: &Database,
    vault: &crate::vault::VaultState,
    id: [u8; 16],
    job: Option<[u8; 16]>,
    log: &(dyn Fn(Stream, &str) + Sync),
    mut on_area: impl FnMut(usize, &str),
    token: &crate::cancel::CancelToken,
) -> Result<Report, RpcError> {
    let v = match vault {
        crate::vault::VaultState::Ready(v) => v,
        crate::vault::VaultState::Unavailable(e) => {
            return Err(RpcError::veltrix(e.code(), e.to_string(), json!({})));
        }
    };
    let server = crate::hostkeys::server(db, id).await?;
    let target = server.login().ok_or_else(|| {
        RpcError::veltrix(
            "SERVER_NO_LOGIN_USER",
            "the server has no user to log in as; set one first",
            json!({}),
        )
    })?;
    let pinned = crate::hostkeys::pinned(db, id).await?;
    let key = crate::serverkeys::load(db, v, id, "inspect the server").await?;
    log(
        Stream::System,
        &format!("Connecting to {} as {}", server.label, target.user),
    );
    let conn = crate::ssh::connect(&target, &pinned, key).await?;
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&lines);
    let raw = read(
        &conn,
        Some(Box::new(move |s: &str| {
            sink.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(s.to_owned())
        })),
        |i, area| {
            log(Stream::System, &format!("Reading {area}"));
            on_area(i, area);
        },
        token,
    )
    .await;
    conn.close().await;
    for line in lines.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
        log(Stream::Stderr, &line);
    }
    let report = store(db, id, job, facts(&raw?)).await?;
    log(
        Stream::System,
        &format!("Inspection done: inspection hash {}", report.hash),
    );
    Ok(report)
}

#[cfg(test)]
mod tests;
