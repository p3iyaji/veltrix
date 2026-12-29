//! Typed remote actions (Engine Spec §10.3 "Remote action model"; Deployment Spec §24; E25-05,
//! owner decisions 2026-12-23).
//!
//! - **The only way to run something on a server.** Each action is a row of [`ACTIONS`]:
//!   name, class (`read` or `change`), whether it may or must use `sudo`, typed parameters, and
//!   either an exact argv template or a fixed `sh` script whose parameters arrive as separate
//!   arguments (`$1`, `$2`, …). No parameter is ever spliced into a shell string, and no action
//!   takes free-form text: packs add actions to this table in their own stories.
//! - **Parameters are validated before anything is sent** ([`ParamKind`]): paths must be
//!   absolute, normalised and under an allowed root (`/srv/veltrix`, the app root, or a root a
//!   plan declares); identifiers match a pattern; numbers fall in a range; modes are octal.
//!   Each argument is then quoted with POSIX single quotes by [`crate::ssh::Connection::exec`].
//! - **Change actions need an authority**: a change plan or deployment that was approved
//!   (§4.11). Without one they're refused locally (`REMOTE_ACTION_NOT_APPROVED`).
//! - **sudo.** `sudo -n --` when the server allows it without a password (checked once per
//!   connection with `sudo -n true`). Otherwise, only for change plans, the plan's password is
//!   given to `sudo -S -p '' --` on stdin; it's kept in memory for the plan only and masked
//!   everywhere. Without it, a prompting sudo is `SSH_PERMISSION_DENIED`.
//! - **Success is the exit status only.** Stderr goes to the log, masked, and is never
//!   interpreted (sudo prints a first-use lecture on AlmaLinux even when it succeeds, S3).

use std::sync::Arc;

use secrecy::{ExposeSecret, SecretString};
use serde_json::{Map, Value, json};

use crate::ipc::jsonrpc::RpcError;
use crate::masking::SecretSet;
use crate::ssh::Connection;

/// Read or change (§10.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Read,
    Change,
}

/// Whether an action runs through `sudo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sudo {
    Never,
    /// When the step asks for it (a privileged folder, say).
    Allowed,
    Required,
}

/// What a parameter may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    /// An absolute, normalised path under one of the context's allowed roots.
    Path,
    /// `^[a-z0-9][a-z0-9._-]{0,62}$`: service, network, volume and user names.
    Ident,
    /// An integer in `min..=max`.
    Int { min: i64, max: i64 },
    /// File permissions in octal: `644`, `0750`.
    Mode,
    /// One of a fixed list.
    Choice(&'static [&'static str]),
    /// An SSH public key, `<type> <base64>` with no comment: Ed25519, ECDSA P-256 or RSA,
    /// and parsed as one before it's sent.
    SshPublicKey,
}

/// A declared parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    pub name: &'static str,
    pub kind: ParamKind,
}

/// A piece of an argv template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Lit(&'static str),
    Param(&'static str),
}

/// How an action becomes a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// An exact argv.
    Argv(&'static [Part]),
    /// `sh -c <script> veltrix <params in declared order>`: the script reads them as `$1`, `$2`.
    Script(&'static str),
}

/// Content built into VELTRIX that an action sends on stdin itself, such as a signing key.
/// It's never a parameter, and a step's preview names it by its label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Input {
    pub label: &'static str,
    pub bytes: &'static [u8],
}

/// Docker's apt repository signing key (E26-03, owner decision 2026-12-28), built in so a
/// server never downloads one. `remote::tests` checks its OpenPGP fingerprint is
/// [`DOCKER_APT_FINGERPRINT`], the one Docker publishes.
pub const DOCKER_APT_KEY: Input = Input {
    label: "Docker's apt signing key, built into VELTRIX (fingerprint 9DC8 5822 9FC7 DD38 854A E2D8 8D81 803C 0EBF CD88)",
    bytes: include_bytes!("remote/docker-ce-deb.asc"),
};
pub const DOCKER_APT_FINGERPRINT: &str = "9DC858229FC7DD38854AE2D88D81803C0EBFCD88";

/// Docker's rpm repository signing key, as [`DOCKER_APT_KEY`].
pub const DOCKER_RPM_KEY: Input = Input {
    label: "Docker's rpm signing key, built into VELTRIX (fingerprint 060A 61C5 1B55 8A7F 742B 77AA C52F EB6B 621E 9F35)",
    bytes: include_bytes!("remote/docker-ce-rpm.asc"),
};
pub const DOCKER_RPM_FINGERPRINT: &str = "060A61C51B558A7F742B77AAC52FEB6B621E9F35";

/// Sets up Docker's apt repository with the built-in key (stdin). Refuses when another
/// Docker repository is configured, so apt never sees two `Signed-By` for one source.
const DOCKER_REPO_APT: &str = r#"set -e
. /etc/os-release
case "$ID" in ubuntu|debian) ;; *) echo "this isn't Ubuntu or Debian" >&2; exit 1;; esac
suite=${UBUNTU_CODENAME:-$VERSION_CODENAME}
[ -n "$suite" ] || { echo "the release's codename couldn't be read" >&2; exit 1; }
if grep -rqs download.docker.com /etc/apt/sources.list /etc/apt/sources.list.d --exclude=docker.sources; then
  echo "another Docker repository is already set up in /etc/apt; remove it first" >&2; exit 1
fi
export DEBIAN_FRONTEND=noninteractive
if [ ! -s /etc/ssl/certs/ca-certificates.crt ]; then apt-get update -q && apt-get install -y -q ca-certificates; fi
install -d -m 0755 /etc/apt/keyrings
t=$(mktemp /etc/apt/keyrings/.veltrix-tmp.XXXXXX); trap 'rm -f -- "$t"' EXIT
cat > "$t"; chmod 0644 "$t"; mv -f -- "$t" /etc/apt/keyrings/docker.asc; trap - EXIT
printf 'Types: deb\nURIs: https://download.docker.com/linux/%s\nSuites: %s\nComponents: stable\nArchitectures: %s\nSigned-By: /etc/apt/keyrings/docker.asc\n' "$ID" "$suite" "$(dpkg --print-architecture)" > /etc/apt/sources.list.d/docker.sources"#;

/// Sets up Docker's rpm repository with the built-in key (stdin), as [`DOCKER_REPO_APT`].
const DOCKER_REPO_DNF: &str = r#"set -e
. /etc/os-release
case " $ID $ID_LIKE " in *" rhel "*|*" almalinux "*) ;; *) echo "this isn't AlmaLinux or another RHEL-compatible system" >&2; exit 1;; esac
if grep -rqs download.docker.com /etc/yum.repos.d --exclude=veltrix-docker-ce.repo; then
  echo "another Docker repository is already set up in /etc/yum.repos.d; remove it first" >&2; exit 1
fi
install -d -m 0755 /etc/pki/rpm-gpg
t=$(mktemp /etc/pki/rpm-gpg/.veltrix-tmp.XXXXXX); trap 'rm -f -- "$t"' EXIT
cat > "$t"; chmod 0644 "$t"; mv -f -- "$t" /etc/pki/rpm-gpg/veltrix-docker-ce.asc; trap - EXIT
rpm --import /etc/pki/rpm-gpg/veltrix-docker-ce.asc
printf '[veltrix-docker-ce]\nname=Docker CE (set up by VELTRIX)\nbaseurl=https://download.docker.com/linux/rhel/$releasever/$basearch/stable\nenabled=1\ngpgcheck=1\ngpgkey=file:///etc/pki/rpm-gpg/veltrix-docker-ce.asc\n' > /etc/yum.repos.d/veltrix-docker-ce.repo"#;

/// Docker 24 or newer with the Compose plugin (the client: the daemon may not be running).
const DOCKER_INSTALLED: &str = r#"v=$(docker --version 2>/dev/null | sed -n 's/^Docker version \([0-9][0-9]*\)\..*/\1/p')
[ -n "$v" ] && [ "$v" -ge 24 ] && docker compose version >/dev/null 2>&1"#;

/// A remote action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    pub name: &'static str,
    pub class: Class,
    pub sudo: Sudo,
    pub params: &'static [Param],
    pub command: Command,
    /// Whether it takes content on stdin.
    pub stdin: bool,
    /// Content built into VELTRIX that the action sends on stdin itself (never a parameter).
    pub input: Option<Input>,
    /// Whether running it twice leaves the same result.
    pub idempotent: bool,
    /// The read action that checks it worked, when there is one.
    pub verify: Option<&'static str>,
}

const PATH: Param = Param {
    name: "path",
    kind: ParamKind::Path,
};

/// Writes stdin to `$1` atomically with mode `$2`: a temporary file in the same folder, synced,
/// given its mode, then renamed into place; removed if anything fails.
const WRITE_FILE: &str = "set -e; d=$(dirname -- \"$1\"); t=$(mktemp \"$d/.veltrix-tmp.XXXXXX\"); \
    trap 'rm -f -- \"$t\"' EXIT; cat > \"$t\"; sync \"$t\" 2>/dev/null || sync; \
    chmod \"$2\" \"$t\"; mv -f -- \"$t\" \"$1\"; trap - EXIT";

const USER: Param = Param {
    name: "user",
    kind: ParamKind::Ident,
};
const KEY: Param = Param {
    name: "key",
    kind: ParamKind::SshPublicKey,
};
const MODE: Param = Param {
    name: "mode",
    kind: ParamKind::Mode,
};
/// Adds key `$2` to user `$1`'s `~/.ssh/authorized_keys` unless it's there: the folder 0700
/// and the file 0600, both owned by the user (E26-03 bootstrap).
const AUTHORIZE_KEY: &str = "set -e; h=$(getent passwd \"$1\" | cut -d: -f6); [ -n \"$h\" ] && [ -d \"$h\" ]; \
    g=$(id -gn -- \"$1\"); install -d -m 700 -o \"$1\" -g \"$g\" -- \"$h/.ssh\"; \
    f=\"$h/.ssh/authorized_keys\"; [ ! -L \"$f\" ]; touch -- \"$f\"; \
    grep -qxF -- \"$2\" \"$f\" || printf '%s\\n' \"$2\" >> \"$f\"; \
    chown -- \"$1:$g\" \"$f\"; chmod 600 -- \"$f\"";

/// The actions (Deployment Spec §24). This story's proving set; packs add the rest.
pub const ACTIONS: &[Action] = &[
    Action {
        name: "inspect.os_release",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Argv(&[Part::Lit("cat"), Part::Lit("/etc/os-release")]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.arch",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Argv(&[Part::Lit("uname"), Part::Lit("-m")]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.system",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Script(crate::inspect::SYSTEM),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.time",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Script(crate::inspect::TIME),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.users",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Script(crate::inspect::USERS),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.docker",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(crate::inspect::DOCKER),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.ports",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(crate::inspect::PORTS),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.services",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Script(crate::inspect::SERVICES),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.firewall",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(crate::inspect::FIREWALL),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.security",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(crate::inspect::SECURITY),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.php",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Script(crate::inspect::PHP),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "inspect.veltrix",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Script(crate::inspect::VELTRIX),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "fs.free_space",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[PATH],
        command: Command::Argv(&[
            Part::Lit("df"),
            Part::Lit("-Pk"),
            Part::Lit("--"),
            Part::Param("path"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "fs.exists",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[PATH],
        command: Command::Argv(&[Part::Lit("test"), Part::Lit("-e"), Part::Param("path")]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "fs.read_file",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[PATH],
        // At most 16 MiB.
        command: Command::Argv(&[
            Part::Lit("head"),
            Part::Lit("-c"),
            Part::Lit("16777216"),
            Part::Lit("--"),
            Part::Param("path"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "fs.mkdir",
        class: Class::Change,
        sudo: Sudo::Allowed,
        params: &[
            PATH,
            Param {
                name: "mode",
                kind: ParamKind::Mode,
            },
        ],
        command: Command::Script("mkdir -p -- \"$1\" && chmod \"$2\" \"$1\""),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "fs.write_file",
        class: Class::Change,
        sudo: Sudo::Allowed,
        params: &[
            PATH,
            Param {
                name: "mode",
                kind: ParamKind::Mode,
            },
        ],
        command: Command::Script(WRITE_FILE),
        stdin: true,
        input: None,
        idempotent: true,
        verify: Some("fs.read_file"),
    },
    // ---- The deploy user (E26-03 bootstrap) ----
    Action {
        name: "user.exists",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[USER],
        command: Command::Argv(&[
            Part::Lit("id"),
            Part::Lit("-u"),
            Part::Lit("--"),
            Part::Param("user"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "user.create",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[USER],
        command: Command::Argv(&[
            Part::Lit("useradd"),
            Part::Lit("--create-home"),
            Part::Lit("--user-group"),
            Part::Lit("--shell"),
            Part::Lit("/bin/bash"),
            Part::Lit("--"),
            Part::Param("user"),
        ]),
        stdin: false,
        input: None,
        idempotent: false,
        verify: Some("user.exists"),
    },
    Action {
        name: "user.has_key",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[USER, KEY],
        command: Command::Script(
            "h=$(getent passwd \"$1\" | cut -d: -f6); [ -n \"$h\" ] && grep -qxF -- \"$2\" \"$h/.ssh/authorized_keys\"",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "user.authorize_key",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[USER, KEY],
        command: Command::Script(AUTHORIZE_KEY),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("user.has_key"),
    },
    Action {
        name: "user.in_group",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[
            USER,
            Param {
                name: "group",
                kind: ParamKind::Choice(&["docker"]),
            },
        ],
        command: Command::Script("id -nG -- \"$1\" | tr ' ' '\\n' | grep -qx -- \"$2\""),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "user.add_group",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[
            USER,
            Param {
                name: "group",
                kind: ParamKind::Choice(&["docker"]),
            },
        ],
        command: Command::Script("usermod -aG \"$2\" -- \"$1\""),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("user.in_group"),
    },
    Action {
        name: "fs.owned",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[PATH, USER, MODE],
        // Owner and group are the user (useradd --user-group), and the mode as `stat` prints it.
        command: Command::Script("[ \"$(stat -c '%U:%G %a' -- \"$1\")\" = \"$2:$2 $3\" ]"),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "fs.own_dir",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[PATH, USER, MODE],
        command: Command::Script(
            "mkdir -p -- \"$1\" && [ ! -L \"$1\" ] && chown -- \"$2:$2\" \"$1\" && chmod \"$3\" \"$1\"",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("fs.owned"),
    },
    Action {
        name: "docker.repo_apt",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        command: Command::Script(DOCKER_REPO_APT),
        stdin: false,
        input: Some(DOCKER_APT_KEY),
        idempotent: true,
        verify: Some("docker.repo_apt_present"),
    },
    Action {
        name: "docker.repo_apt_present",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(
            "[ \"$(cat)\" = \"$(cat /etc/apt/keyrings/docker.asc 2>/dev/null)\" ] && grep -qs '^URIs: https://download.docker.com/' /etc/apt/sources.list.d/docker.sources",
        ),
        stdin: false,
        input: Some(DOCKER_APT_KEY),
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.repo_dnf",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        command: Command::Script(DOCKER_REPO_DNF),
        stdin: false,
        input: Some(DOCKER_RPM_KEY),
        idempotent: true,
        verify: Some("docker.repo_dnf_present"),
    },
    Action {
        name: "docker.repo_dnf_present",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(
            "[ \"$(cat)\" = \"$(cat /etc/pki/rpm-gpg/veltrix-docker-ce.asc 2>/dev/null)\" ] && [ -f /etc/yum.repos.d/veltrix-docker-ce.repo ]",
        ),
        stdin: false,
        input: Some(DOCKER_RPM_KEY),
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.install_apt",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        command: Command::Script(concat!(
            "export DEBIAN_FRONTEND=noninteractive; apt-get update -q && apt-get install -y -q ",
            "docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin"
        )),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("docker.installed"),
    },
    Action {
        name: "docker.install_dnf",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        command: Command::Argv(&[
            Part::Lit("dnf"),
            Part::Lit("install"),
            Part::Lit("-y"),
            Part::Lit("-q"),
            Part::Lit("docker-ce"),
            Part::Lit("docker-ce-cli"),
            Part::Lit("containerd.io"),
            Part::Lit("docker-buildx-plugin"),
            Part::Lit("docker-compose-plugin"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("docker.installed"),
    },
    Action {
        name: "docker.installed",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(DOCKER_INSTALLED),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.enable",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        command: Command::Argv(&[
            Part::Lit("systemctl"),
            Part::Lit("enable"),
            Part::Lit("--now"),
            Part::Lit("docker"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("docker.active"),
    },
    Action {
        name: "docker.active",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Argv(&[
            Part::Lit("systemctl"),
            Part::Lit("is-active"),
            Part::Lit("--quiet"),
            Part::Lit("docker"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.smoke",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        // The pinned busybox probe, by digest: Docker pulls and runs a container.
        command: Command::Argv(&[
            Part::Lit("docker"),
            Part::Lit("run"),
            Part::Lit("--rm"),
            Part::Lit("--pull=missing"),
            Part::Lit(crate::runtime::check::PROBE_IMAGE),
            Part::Lit("true"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
];

/// The action called `name`.
pub fn find(name: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.name == name)
}

/// What allows a change action: an approved plan or deployment (§4.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authority {
    ChangePlan([u8; 16]),
    Deployment([u8; 16]),
}

/// Where masked stderr goes.
pub type LogSink = Box<dyn Fn(&str) + Send + Sync>;

/// Where and how actions may run.
pub struct Context {
    /// Folders paths must be under.
    pub roots: Vec<String>,
    /// For change actions.
    pub authority: Option<Authority>,
    /// A change plan's sudo password, in memory for that plan only.
    pub sudo_password: Option<SecretString>,
    /// The job's secrets, masked in what's logged.
    pub secrets: Option<Arc<SecretSet>>,
    /// Where masked stderr goes (the job log).
    pub log: Option<LogSink>,
    /// Whether `sudo -n true` works on this connection: `None` until checked.
    pub passwordless_sudo: Option<bool>,
}

impl std::fmt::Debug for Context {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context")
            .field("roots", &self.roots)
            .field("authority", &self.authority)
            .field("sudo_password", &self.sudo_password.as_ref().map(|_| "•••"))
            .finish_non_exhaustive()
    }
}

impl Context {
    /// A context for reads under `roots`.
    pub fn new(roots: Vec<String>) -> Self {
        Self {
            roots,
            authority: None,
            sudo_password: None,
            secrets: None,
            log: None,
            passwordless_sudo: None,
        }
    }
}

/// What an action produced. Stdout is the action's result; stderr is masked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub stdout: Vec<u8>,
    pub stderr: String,
}

fn invalid(action: &str, why: impl Into<String>) -> RpcError {
    RpcError::veltrix(
        "REMOTE_ACTION_INVALID",
        format!("{action}: {}", why.into()),
        json!({ "action": action }),
    )
}

/// Whether `path` is absolute, normalised and under one of `roots`.
pub fn path_allowed(path: &str, roots: &[String]) -> Result<(), String> {
    if path.len() > 4096 {
        return Err("the path is too long".into());
    }
    if !path.starts_with('/') {
        return Err(format!("{path:?} isn't an absolute path"));
    }
    if path.chars().any(|c| c.is_control()) {
        return Err("the path contains a control character".into());
    }
    if path.len() > 1 && path.ends_with('/') {
        return Err(format!("{path:?} ends with '/'"));
    }
    if path
        .split('/')
        .skip(1)
        .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return Err(format!("{path:?} isn't a normalised path"));
    }
    let under = |root: &String| {
        let root = root.trim_end_matches('/');
        !root.is_empty() && (path == root || path.starts_with(&format!("{root}/")))
    };
    if roots.iter().any(under) {
        Ok(())
    } else {
        Err(format!("{path:?} isn't under {}", roots.join(" or ")))
    }
}

/// `<type> <base64>`: an Ed25519, ECDSA P-256 or RSA public key that parses, without a comment.
pub fn ssh_public_key_ok(s: &str) -> bool {
    let mut parts = s.split(' ');
    let (Some(kind), Some(body), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    s.len() <= 16_384
        && matches!(kind, "ssh-ed25519" | "ecdsa-sha2-nistp256" | "ssh-rsa")
        && !body.is_empty()
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
        && russh::keys::PublicKey::from_openssh(s).is_ok()
}

fn ident_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 63
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(c))
}

/// The argv for `action` with `params`, validated against the action's declarations and
/// `roots`. Parameters it doesn't declare are refused.
pub fn argv(
    action: &Action,
    params: &Map<String, Value>,
    roots: &[String],
) -> Result<Vec<String>, RpcError> {
    let name = action.name;
    if let Some(extra) = params
        .keys()
        .find(|k| !action.params.iter().any(|p| p.name == k.as_str()))
    {
        return Err(invalid(name, format!("it has no parameter {extra:?}")));
    }
    let mut values: Vec<(&'static str, String)> = Vec::new();
    for p in action.params {
        let v = params
            .get(p.name)
            .ok_or_else(|| invalid(name, format!("{} is required", p.name)))?;
        let text = match p.kind {
            ParamKind::Path => {
                let s = v
                    .as_str()
                    .ok_or_else(|| invalid(name, format!("{} must be text", p.name)))?;
                path_allowed(s, roots).map_err(|why| invalid(name, why))?;
                s.to_owned()
            }
            ParamKind::Ident => {
                let s = v.as_str().filter(|s| ident_ok(s)).ok_or_else(|| {
                    invalid(
                        name,
                        format!(
                            "{} must be a name like web-1 (lower case, digits, . _ -)",
                            p.name
                        ),
                    )
                })?;
                s.to_owned()
            }
            ParamKind::Int { min, max } => {
                let n = v
                    .as_i64()
                    .filter(|n| (min..=max).contains(n))
                    .ok_or_else(|| {
                        invalid(
                            name,
                            format!("{} must be a whole number from {min} to {max}", p.name),
                        )
                    })?;
                n.to_string()
            }
            ParamKind::Mode => {
                let s = v.as_str().unwrap_or_default();
                let ok =
                    (3..=4).contains(&s.len()) && s.bytes().all(|c| (b'0'..=b'7').contains(&c));
                if !ok {
                    return Err(invalid(
                        name,
                        format!("{} must be an octal mode such as 644", p.name),
                    ));
                }
                s.to_owned()
            }
            ParamKind::SshPublicKey => {
                let s = v.as_str().filter(|s| ssh_public_key_ok(s)).ok_or_else(|| {
                    invalid(
                        name,
                        format!(
                            "{} must be an SSH public key (type and key, no comment)",
                            p.name
                        ),
                    )
                })?;
                s.to_owned()
            }
            ParamKind::Choice(options) => {
                let s = v.as_str().filter(|s| options.contains(s)).ok_or_else(|| {
                    invalid(
                        name,
                        format!("{} must be one of {}", p.name, options.join(", ")),
                    )
                })?;
                s.to_owned()
            }
        };
        values.push((p.name, text));
    }
    let value = |n: &str| values.iter().find(|(k, _)| *k == n).map(|(_, v)| v.clone());
    Ok(match action.command {
        Command::Argv(parts) => parts
            .iter()
            .map(|p| match p {
                Part::Lit(s) => Ok((*s).to_owned()),
                Part::Param(n) => value(n).ok_or_else(|| {
                    invalid(
                        name,
                        format!("the template names {n}, which isn't declared"),
                    )
                }),
            })
            .collect::<Result<_, _>>()?,
        Command::Script(script) => {
            let mut argv = vec![
                "sh".to_owned(),
                "-c".to_owned(),
                script.to_owned(),
                "veltrix".to_owned(),
            ];
            argv.extend(values.into_iter().map(|(_, v)| v));
            argv
        }
    })
}

/// Everything about running action `name` that doesn't need the server: the action, its argv
/// (without any sudo prefix) and whether it goes through sudo. Refuses unknown actions, change
/// actions without an authority, missing or unexpected content, sudo the action doesn't allow,
/// and invalid parameters.
pub fn prepare(
    ctx: &Context,
    name: &str,
    params: &Map<String, Value>,
    use_sudo: bool,
    has_stdin: bool,
) -> Result<(&'static Action, Vec<String>, bool), RpcError> {
    let action = find(name).ok_or_else(|| {
        RpcError::veltrix(
            "REMOTE_ACTION_UNKNOWN",
            format!("there's no remote action {name:?}"),
            json!({ "action": name }),
        )
    })?;
    if action.class == Class::Change && ctx.authority.is_none() {
        return Err(RpcError::veltrix(
            "REMOTE_ACTION_NOT_APPROVED",
            format!(
                "{name} changes the server, so it only runs as a step of an approved change plan or deployment"
            ),
            json!({ "action": name }),
        ));
    }
    if action.stdin != has_stdin {
        return Err(invalid(
            name,
            if action.stdin {
                "it needs content"
            } else {
                "it takes no content"
            },
        ));
    }
    if action.sudo == Sudo::Never && use_sudo {
        return Err(invalid(name, "it never runs with sudo"));
    }
    let argv = argv(action, params, &ctx.roots)?;
    let sudo = action.sudo == Sudo::Required || (action.sudo == Sudo::Allowed && use_sudo);
    Ok((action, argv, sudo))
}

/// Runs action `name` with `params` on `conn`; `use_sudo` asks for sudo where the action
/// allows it. `stdin` is the content for actions that take it.
pub async fn run(
    conn: &Connection,
    ctx: &mut Context,
    name: &str,
    params: &Map<String, Value>,
    use_sudo: bool,
    stdin: Option<&[u8]>,
) -> Result<Outcome, RpcError> {
    let (action, mut argv, sudo) = prepare(ctx, name, params, use_sudo, stdin.is_some())?;
    let stdin = stdin.or(action.input.map(|i| i.bytes));
    let mut input: Vec<u8> = Vec::new();
    if sudo {
        let passwordless = match ctx.passwordless_sudo {
            Some(p) => p,
            None => {
                let probe = conn
                    .exec(&["sudo", "-n", "true"], None)
                    .await
                    .map_err(RpcError::from)?;
                let p = probe.status == Some(0);
                ctx.passwordless_sudo = Some(p);
                p
            }
        };
        let prefix: Vec<String> = if passwordless {
            vec!["sudo".into(), "-n".into(), "--".into()]
        } else if let Some(pw) = &ctx.sudo_password {
            input.extend_from_slice(pw.expose_secret().as_bytes());
            input.push(b'\n');
            vec![
                "sudo".into(),
                "-S".into(),
                "-p".into(),
                String::new(),
                "--".into(),
            ]
        } else {
            return Err(RpcError::veltrix(
                "SSH_PERMISSION_DENIED",
                format!(
                    "{name} needs sudo, which asks for a password on this server; only a change plan can give it"
                ),
                json!({ "action": name }),
            ));
        };
        argv.splice(0..0, prefix);
    }
    if let Some(content) = stdin {
        input.extend_from_slice(content);
    }
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let out = conn
        .exec(&refs, (sudo || stdin.is_some()).then_some(input.as_slice()))
        .await
        .map_err(RpcError::from)?;
    // Masked: the job's secrets and the sudo password.
    let mut secrets: Vec<(String, SecretString)> = Vec::new();
    if let Some(pw) = &ctx.sudo_password {
        secrets.push(("sudo password".into(), pw.clone()));
    }
    let raw = String::from_utf8_lossy(&out.stderr).into_owned();
    let mut stderr = SecretSet::new(secrets).mask(&raw);
    if let Some(set) = &ctx.secrets {
        stderr = set.mask(&stderr);
    }
    if let Some(log) = &ctx.log
        && !stderr.trim().is_empty()
    {
        log(&stderr);
    }
    match out.status {
        Some(0) => Ok(Outcome {
            stdout: out.stdout,
            stderr,
        }),
        status => Err(RpcError::veltrix(
            "REMOTE_ACTION_FAILED",
            format!(
                "{name} failed on the server (exit {})",
                status.map_or("none".to_owned(), |s| s.to_string())
            ),
            json!({ "action": name, "exit_status": status, "stderr": stderr }),
        )),
    }
}

#[cfg(test)]
mod tests;
