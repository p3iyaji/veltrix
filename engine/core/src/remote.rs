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
    /// As [`ParamKind::Ident`], up to 200 characters: Docker names made of several identifiers,
    /// such as `<slug>-<env>-<service>-data`.
    Name,
    /// An integer in `min..=max`.
    Int { min: i64, max: i64 },
    /// File permissions in octal: `644`, `0750`.
    Mode,
    /// One of a fixed list.
    Choice(&'static [&'static str]),
    /// An SSH public key, `<type> <base64>` with no comment: Ed25519, ECDSA P-256 or RSA,
    /// and parsed as one before it's sent.
    SshPublicKey,
    /// A container image pinned by digest: `<name>[:<tag>]@sha256:<64 hex>`.
    ImageRef,
    /// An image ID or file digest: `sha256:<64 hex>`.
    Digest,
}

/// Whether `s` is `sha256:<64 lower-case hex>`.
pub fn digest_ok(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|h| {
        h.len() == 64
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// Whether `s` is an image reference pinned by digest, `<name>[:<tag>]@sha256:<64 hex>`.
pub fn image_ref_ok(s: &str) -> bool {
    let Some((named, digest)) = s.split_once("@sha256:") else {
        return false;
    };
    let hex = |d: &str| {
        d.len() == 64
            && d.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    // A tag follows the last ':' after the last '/' (a registry port comes before it).
    let slash = named.rfind('/').unwrap_or(0);
    let (name, tag) = match named[slash..].find(':') {
        Some(i) => (&named[..slash + i], Some(&named[slash + i + 1..])),
        None => (named, None),
    };
    let name_ok = !name.is_empty()
        && name.len() <= 255
        && name
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphanumeric())
        && !name.contains("..")
        && !name.contains("//")
        && !name.ends_with('/')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"./:_-".contains(&b));
    let tag_ok = tag.is_none_or(|t| {
        !t.is_empty()
            && t.len() <= 128
            && t.bytes()
                .next()
                .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
            && t.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    });
    hex(digest) && name_ok && tag_ok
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

/// The UID Caddy runs as in the edge container (Deployment Spec §3.4): not root, and not the
/// deploy user, so the 0600/0700 files it owns stay unreadable; it gets the deploy user's
/// group to read the 0750 folders and 0644 static files.
pub const EDGE_UID: &str = "65532";

/// The edge proxy's Caddyfile (`caddy/edge 1.0.0`): the admin API only inside the container,
/// a health route on port 80, and one site file per environment.
pub const EDGE_CADDYFILE: Input = Input {
    label: "VELTRIX's edge Caddyfile (caddy/edge 1.0.0)",
    bytes: b"# generated by VELTRIX - caddy/edge 1.0.0. Sites live in sites/*.caddy, one per environment.\n\
{\n\
\tadmin localhost:2019\n\
}\n\
\n\
:80 {\n\
\trespond /.well-known/veltrix-edge \"ok\" 200\n\
\trespond 404\n\
}\n\
\n\
import sites/*.caddy\n",
};

/// Writes what `$producer` prints to `/srv/veltrix/_edge/<file>` atomically, owned by the
/// deploy user (`$1`), mode 0640, so Caddy reads it through the group.
macro_rules! edge_write {
    ($file:literal, $producer:literal) => {
        concat!(
            "set -e; d=/srv/veltrix/_edge; t=$(mktemp \"$d/.veltrix-tmp.XXXXXX\"); ",
            "trap 'rm -f -- \"$t\"' EXIT; ",
            $producer,
            " > \"$t\"; chown -- \"$1:$1\" \"$t\"; chmod 0640 \"$t\"; mv -f -- \"$t\" \"$d/",
            $file,
            "\"; trap - EXIT"
        )
    };
}

/// A shell function printing the edge compose file for user `$1` and image `$2`.
macro_rules! edge_compose {
    () => {
        r#"compose() { g=$(id -g -- "$1") || return 1; printf '%s\n' \
'# generated by VELTRIX - caddy/edge-compose 1.0.0' \
'name: veltrix-edge' \
'services:' \
'  caddy:' \
"    image: $2" \
'    container_name: veltrix-edge' \
'    restart: unless-stopped' \
"    user: \"65532:$g\"" \
'    command: ["caddy", "run", "--config", "/srv/veltrix/_edge/Caddyfile", "--adapter", "caddyfile"]' \
'    cap_drop: [ALL]' \
'    cap_add: [NET_BIND_SERVICE]' \
'    ports: ["80:80", "443:443", "443:443/udp"]' \
'    networks: [veltrix-edge]' \
'    volumes:' \
'      - veltrix-edge-data:/data' \
'      - veltrix-edge-config:/config' \
'      - /srv/veltrix:/srv/veltrix:ro' \
'networks:' \
'  veltrix-edge: { external: true }' \
'volumes:' \
'  veltrix-edge-data: { name: veltrix-edge-data, external: true }' \
'  veltrix-edge-config: { name: veltrix-edge-config, external: true }'; }
"#
    };
}

const IMAGE: Param = Param {
    name: "image",
    kind: ParamKind::ImageRef,
};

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
const ROOT: Param = Param {
    name: "root",
    kind: ParamKind::Path,
};
/// A deployment ID (a lower-case UUID).
const LOCK_ID: Param = Param {
    name: "id",
    kind: ParamKind::Ident,
};
/// Seconds a lock lasts without a refresh.
const LOCK_TTL: Param = Param {
    name: "ttl",
    kind: ParamKind::Int { min: 1, max: 3600 },
};
const DIGEST: Param = Param {
    name: "digest",
    kind: ParamKind::Digest,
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

const RID: Param = Param {
    name: "rid",
    kind: ParamKind::Ident,
};
const SLUG: Param = Param {
    name: "slug",
    kind: ParamKind::Ident,
};
const ENVIRONMENT: Param = Param {
    name: "environment",
    kind: ParamKind::Ident,
};
const SERVICE: Param = Param {
    name: "service",
    kind: ParamKind::Ident,
};
const NAME: Param = Param {
    name: "name",
    kind: ParamKind::Name,
};
/// A Compose project.
const PROJECT: Param = Param {
    name: "project",
    kind: ParamKind::Name,
};

/// What a deployment needs from its server, as `key=value` lines; empty when it isn't there.
const DEPLOY_CHECK: &str = r#"v=$(docker version --format '{{.Server.Version}}' 2>/dev/null) || v=; echo "docker=$v"
c=$(docker compose version --short 2>/dev/null) || c=; echo "compose=$c"
e=$(docker inspect --format '{{.State.Running}}' veltrix-edge 2>/dev/null) || e=; echo "edge=$e"
n=; docker network inspect veltrix-edge >/dev/null 2>&1 && n=yes; echo "edge_network=$n"
s=; [ -w /srv/veltrix/_edge/sites ] && s=yes; echo "sites=$s""#;

/// Compose project `$1`'s containers, one per line: service, state, health, restarts, image.
const PROJECT_CONTAINERS: &str = r#"ids=$(docker ps --all --quiet --filter "label=com.docker.compose.project=$1") || exit 1
[ -z "$ids" ] || docker inspect --format '{{index .Config.Labels "com.docker.compose.service"}} {{.State.Status}} {{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}} {{.RestartCount}} {{.Config.Image}}' $ids"#;

/// The last lines service `$2` of Compose project `$1` printed.
const SERVICE_LOGS: &str = r#"id=$(docker ps --all --quiet --filter "label=com.docker.compose.project=$1" --filter "label=com.docker.compose.service=$2" | head -n 1)
[ -z "$id" ] || docker logs --tail 20 "$id" 2>&1"#;

/// `<mode> <sha256>` of file `$1`, or `missing` (also for a link or a folder).
const CHECK_FILE: &str = r#"set -e; if [ -f "$1" ] && [ ! -L "$1" ]; then m=$(stat -c %a -- "$1"); h=$(sha256sum < "$1"); echo "$m ${h%% *}"; else echo missing; fi"#;

/// Makes `releases/<rid>/` (`$1` the app root, `$2` the rid) for deployment `$3`. A folder this
/// deployment made carries its ID in `.deployment`, so only its own is ever removed. Prints
/// `new`, `ours` (made by an earlier try), `existing` (another deployment's) or `active`.
const RELEASE_BEGIN: &str = r#"set -e; umask 027; d="$1/releases"; r="$d/$2"
mkdir -p -- "$d"; chmod 750 "$d"
if [ "$(readlink -- "$1/current" 2>/dev/null)" = "releases/$2" ]; then echo active
elif mkdir -- "$r" 2>/dev/null; then chmod 750 "$r"; printf '%s\n' "$3" > "$r/.deployment"; echo new
elif [ -L "$r" ] || [ ! -d "$r" ]; then echo "$r isn't a folder" >&2; exit 1
elif [ "$(cat -- "$r/.deployment" 2>/dev/null)" = "$3" ]; then echo ours
else echo existing; fi"#;

/// Removes what deployment `$3` wrote for release `$2`, only when it made the release's folder.
/// The folder, with the mark that says whose it is, goes last.
const RELEASE_REMOVE: &str = r#"set -e; r="$1/releases/$2"
if [ ! -L "$r" ] && [ "$(cat -- "$r/.deployment" 2>/dev/null)" = "$3" ] && [ "$(readlink -- "$1/current" 2>/dev/null)" != "releases/$2" ]; then
rm -rf -- "$1/secrets/$2"; rm -f -- "$1/env/$2.env"; rm -rf -- "$r"; echo removed; else echo kept; fi"#;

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
    Action {
        name: "edge.network_exists",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Argv(&[
            Part::Lit("docker"),
            Part::Lit("network"),
            Part::Lit("inspect"),
            Part::Lit("--format"),
            Part::Lit("{{.Name}}"),
            Part::Lit("veltrix-edge"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "edge.network",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        command: Command::Argv(&[
            Part::Lit("docker"),
            Part::Lit("network"),
            Part::Lit("create"),
            Part::Lit("veltrix-edge"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("edge.network_exists"),
    },
    Action {
        name: "edge.caddyfile_present",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(
            "[ \"$(cat)\" = \"$(cat /srv/veltrix/_edge/Caddyfile 2>/dev/null)\" ]",
        ),
        stdin: false,
        input: Some(EDGE_CADDYFILE),
        idempotent: true,
        verify: None,
    },
    Action {
        name: "edge.write_caddyfile",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[USER],
        command: Command::Script(edge_write!("Caddyfile", "cat")),
        stdin: false,
        input: Some(EDGE_CADDYFILE),
        idempotent: true,
        verify: Some("edge.caddyfile_present"),
    },
    Action {
        name: "edge.compose_present",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[USER, IMAGE],
        command: Command::Script(concat!(
            edge_compose!(),
            "[ \"$(compose \"$1\" \"$2\")\" = \"$(cat /srv/veltrix/_edge/compose.yaml 2>/dev/null)\" ]"
        )),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "edge.write_compose",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[USER, IMAGE],
        command: Command::Script(concat!(
            edge_compose!(),
            edge_write!("compose.yaml", "compose \"$1\" \"$2\"")
        )),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("edge.compose_present"),
    },
    Action {
        name: "edge.volumes_ready",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(
            "for v in data config; do m=$(docker volume inspect --format '{{.Mountpoint}}' \"veltrix-edge-$v\" 2>/dev/null) && [ \"$(stat -c %u -- \"$m\")\" = 65532 ] || exit 1; done",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "edge.volumes",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[IMAGE],
        command: Command::Script(
            "set -e; for v in data config; do docker volume create \"veltrix-edge-$v\" >/dev/null; done; docker run --rm --user 0 --network none --entrypoint chown -v veltrix-edge-data:/data -v veltrix-edge-config:/config \"$1\" -R 65532:65532 /data /config",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("edge.volumes_ready"),
    },
    Action {
        name: "edge.running",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[IMAGE],
        command: Command::Script(
            "[ \"$(docker inspect --format '{{.State.Running}} {{.Config.Image}}' veltrix-edge 2>/dev/null)\" = \"true $1\" ]",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "edge.up",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        command: Command::Argv(&[
            Part::Lit("docker"),
            Part::Lit("compose"),
            Part::Lit("--file"),
            Part::Lit("/srv/veltrix/_edge/compose.yaml"),
            Part::Lit("up"),
            Part::Lit("--detach"),
            Part::Lit("--remove-orphans"),
            Part::Lit("--quiet-pull"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "edge.check",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        command: Command::Argv(&[
            Part::Lit("docker"),
            Part::Lit("run"),
            Part::Lit("--rm"),
            Part::Lit("--network"),
            Part::Lit("host"),
            Part::Lit(crate::runtime::check::PROBE_IMAGE),
            Part::Lit("sh"),
            Part::Lit("-c"),
            Part::Lit(
                "for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do wget -q -O /dev/null http://127.0.0.1/.well-known/veltrix-edge && exit 0; sleep 1; done; exit 1",
            ),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "firewall.web_open_ufw",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(
            "s=$(ufw status) || exit 1; for r in 80/tcp 443/tcp 443/udp; do printf '%s\\n' \"$s\" | grep -Eq \"^$r +ALLOW\" || exit 1; done",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "firewall.open_web_ufw",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        command: Command::Script("ufw allow 80/tcp && ufw allow 443/tcp && ufw allow 443/udp"),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("firewall.web_open_ufw"),
    },
    Action {
        name: "firewall.web_open_firewalld",
        class: Class::Read,
        sudo: Sudo::Allowed,
        params: &[],
        command: Command::Script(
            "firewall-cmd --query-service=http && firewall-cmd --query-service=https && firewall-cmd --query-port=443/udp",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "firewall.open_web_firewalld",
        class: Class::Change,
        sudo: Sudo::Required,
        params: &[],
        command: Command::Script(
            "firewall-cmd --permanent --add-service=http --add-service=https --add-port=443/udp && firewall-cmd --reload",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("firewall.web_open_firewalld"),
    },
    // ---- Image transfer (E28-02, Deployment Spec §7.1) ----
    Action {
        name: "docker.image_id",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[DIGEST],
        // Prints the ID, or nothing when the server doesn't have the image.
        command: Command::Script(
            "docker image inspect --format '{{.Id}}' -- \"$1\" 2>/dev/null || true",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.root_dir",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Argv(&[
            Part::Lit("docker"),
            Part::Lit("info"),
            Part::Lit("--format"),
            Part::Lit("{{.DockerRootDir}}"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "tool.zstd",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Script(
            "if command -v zstd >/dev/null 2>&1; then echo yes; else echo no; fi",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "fs.file_size",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[PATH],
        // The size in bytes, 0 when there's no such file; a link or folder is refused.
        command: Command::Script(
            "if [ -L \"$1\" ] || [ -d \"$1\" ]; then exit 3; elif [ -e \"$1\" ]; then wc -c < \"$1\"; else echo 0; fi",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "fs.sha256",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[PATH],
        command: Command::Argv(&[Part::Lit("sha256sum"), Part::Lit("--"), Part::Param("path")]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "transfer.append",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[PATH],
        // Appends stdin to a spool file (created 0600); a link is refused.
        command: Command::Script("set -e; [ ! -L \"$1\" ]; umask 077; cat >> \"$1\""),
        stdin: true,
        input: None,
        idempotent: false,
        verify: Some("fs.file_size"),
    },
    Action {
        name: "fs.rename",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[
            Param {
                name: "from",
                kind: ParamKind::Path,
            },
            Param {
                name: "to",
                kind: ParamKind::Path,
            },
        ],
        command: Command::Argv(&[
            Part::Lit("mv"),
            Part::Lit("-f"),
            Part::Lit("--"),
            Part::Param("from"),
            Part::Param("to"),
        ]),
        stdin: false,
        input: None,
        idempotent: false,
        verify: Some("fs.exists"),
    },
    Action {
        name: "fs.remove",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[PATH],
        command: Command::Argv(&[
            Part::Lit("rm"),
            Part::Lit("-f"),
            Part::Lit("--"),
            Part::Param("path"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.load",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[
            PATH,
            Param {
                name: "compression",
                kind: ParamKind::Choice(&["zstd", "gzip"]),
            },
        ],
        command: Command::Script(
            "set -e; if [ \"$2\" = zstd ]; then zstd -dcq -- \"$1\"; else gzip -dc -- \"$1\"; fi | docker load -q",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        // The transfer checks the loaded image's ID itself.
        verify: None,
    },
    Action {
        name: "docker.tag_release",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[
            DIGEST,
            Param {
                name: "slug",
                kind: ParamKind::Ident,
            },
            Param {
                name: "rid",
                kind: ParamKind::Ident,
            },
        ],
        // veltrix.local/<slug>:<rid> (Deployment Spec §6.2).
        command: Command::Script("docker tag \"$1\" \"veltrix.local/$2:$3\""),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    // The server lock (Deployment Spec §9, E29-02), as the deploy user. `$1` is the app root;
    // the lock is `$1/.veltrix/deploy.lock`, written with umask 077 (0600). Times are the
    // server's (`date +%s`), and each prints `<result> <server time>`. The content comes on
    // stdin as a JSON object without its closing brace; the times are appended here, so
    // `expires_at` is always the last field. Refresh, release and take over check the lock and
    // then change it; `flock` on `deploy.lock.guard` keeps those two together, so none of them
    // can act on a lock that was replaced in between. The kernel drops it when the command ends.
    Action {
        name: "lock.read",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[ROOT],
        // The server time, then the lock's content when there is one. A lock that's empty or not
        // a regular file is still in the way of `ln`, so it's reported, not taken for free.
        command: Command::Script(
            "date +%s; l=\"$1/.veltrix/deploy.lock\"; if [ -f \"$l\" ] && [ ! -L \"$l\" ] && [ -s \"$l\" ]; then cat -- \"$l\"; \
             elif [ -e \"$l\" ] || [ -L \"$l\" ]; then echo '(empty, or not a regular file)'; fi",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "lock.acquire",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[ROOT, LOCK_ID, LOCK_TTL],
        // Written to a temporary file, then hard-linked into place: `ln` fails when the lock
        // exists, so exactly one acquirer wins.
        command: Command::Script(
            "set -e; [ -d \"$1\" ] || { mkdir -p -- \"$1\"; chmod 750 -- \"$1\"; }; umask 077; \
             d=\"$1/.veltrix\"; mkdir -p -- \"$d\"; now=$(date +%s); t=\"$d/deploy.lock.$2.tmp\"; \
             { cat; printf ',\"acquired_at\":%s,\"refreshed_at\":%s,\"expires_at\":%s}\\n' \"$now\" \"$now\" \"$((now + $3))\"; } > \"$t\"; \
             if ln -- \"$t\" \"$d/deploy.lock\" 2>/dev/null; then r=acquired; else r=held; fi; \
             rm -f -- \"$t\"; echo \"$r $now\"",
        ),
        stdin: true,
        input: None,
        idempotent: false,
        verify: Some("lock.read"),
    },
    Action {
        name: "lock.refresh",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[
            ROOT,
            LOCK_ID,
            LOCK_TTL,
            Param {
                name: "acquired",
                kind: ParamKind::Int {
                    min: 0,
                    max: 99_999_999_999,
                },
            },
        ],
        // Only our own lock: checked, replaced by rename, then read back (`lost` otherwise).
        command: Command::Script(
            "set -e; umask 077; l=\"$1/.veltrix/deploy.lock\"; m=\"\\\"deployment_id\\\":\\\"$2\\\"\"; \
             [ -d \"$1/.veltrix\" ] || { echo \"lost $(date +%s)\"; exit 0; }; exec 9>\"$l.guard\"; flock 9; now=$(date +%s); \
             grep -qF -- \"$m\" \"$l\" 2>/dev/null || { echo \"lost $now\"; exit 0; }; t=\"$l.$2.tmp\"; \
             { cat; printf ',\"acquired_at\":%s,\"refreshed_at\":%s,\"expires_at\":%s}\\n' \"$4\" \"$now\" \"$((now + $3))\"; } > \"$t\"; \
             mv -f -- \"$t\" \"$l\"; if grep -qF -- \"$m\" \"$l\"; then echo \"ok $now\"; else echo \"lost $now\"; fi",
        ),
        stdin: true,
        input: None,
        idempotent: true,
        verify: Some("lock.read"),
    },
    Action {
        name: "lock.release",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[ROOT, LOCK_ID],
        // Removes the lock only when it's ours.
        command: Command::Script(
            "set -e; umask 077; l=\"$1/.veltrix/deploy.lock\"; \
             [ -d \"$1/.veltrix\" ] || { echo \"not_ours $(date +%s)\"; exit 0; }; exec 9>\"$l.guard\"; flock 9; now=$(date +%s); \
             if grep -qF -- \"\\\"deployment_id\\\":\\\"$2\\\"\" \"$l\" 2>/dev/null; then rm -f -- \"$l\"; echo \"released $now\"; \
             else echo \"not_ours $now\"; fi",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("lock.read"),
    },
    Action {
        name: "lock.take_over",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[
            ROOT,
            LOCK_ID,
            Param {
                name: "expires",
                kind: ParamKind::Int {
                    min: 0,
                    max: 99_999_999_999,
                },
            },
        ],
        // Moves a stale lock aside as evidence, only if it's still the one seen (holder `$2`,
        // `expires_at` `$3`) and still expired by server time. Keeps the last 5 stale files.
        command: Command::Script(
            "set -e; umask 077; d=\"$1/.veltrix\"; l=\"$d/deploy.lock\"; \
             [ -d \"$d\" ] || { echo \"gone $(date +%s)\"; exit 0; }; exec 9>\"$l.guard\"; flock 9; now=$(date +%s); \
             grep -qF -- \"\\\"deployment_id\\\":\\\"$2\\\"\" \"$l\" 2>/dev/null || { echo \"gone $now\"; exit 0; }; \
             grep -qF -- \"\\\"expires_at\\\":$3}\" \"$l\" 2>/dev/null || { echo \"changed $now\"; exit 0; }; \
             [ \"$now\" -gt \"$3\" ] || { echo \"fresh $now\"; exit 0; }; \
             mv -- \"$l\" \"$d/deploy.lock.stale-$now\" 2>/dev/null || { echo \"gone $now\"; exit 0; }; \
             ls -1t -- \"$d\"/deploy.lock.stale-* 2>/dev/null | tail -n +6 | while IFS= read -r f; do rm -f -- \"$f\"; done; \
             echo \"moved $now\"",
        ),
        stdin: false,
        input: None,
        idempotent: false,
        verify: Some("lock.read"),
    },
    // ---- Preparing a Compose deployment (E29-03 part 2, Deployment Spec §12.2 S4-S7) ----
    Action {
        name: "deploy.check",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[],
        command: Command::Script(DEPLOY_CHECK),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.project_containers",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[PROJECT],
        command: Command::Script(PROJECT_CONTAINERS),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.service_logs",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[PROJECT, SERVICE],
        command: Command::Script(SERVICE_LOGS),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "fs.check_file",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[PATH],
        command: Command::Script(CHECK_FILE),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "release.begin",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[ROOT, RID, LOCK_ID],
        command: Command::Script(RELEASE_BEGIN),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("fs.exists"),
    },
    Action {
        name: "release.remove",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[ROOT, RID, LOCK_ID],
        command: Command::Script(RELEASE_REMOVE),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("fs.exists"),
    },
    Action {
        name: "docker.release_image",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[SLUG, RID],
        command: Command::Script(
            // Prints the ID of `veltrix.local/<slug>:<rid>`, or nothing.
            "docker image inspect --format '{{.Id}}' -- \"veltrix.local/$1:$2\" 2>/dev/null || true",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.untag_release",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[SLUG, RID],
        command: Command::Script(
            // Without `--force`: an image a container uses stays.
            "docker image inspect -- \"veltrix.local/$1:$2\" >/dev/null 2>&1 || exit 0; docker image rm -- \"veltrix.local/$1:$2\" >/dev/null",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("docker.release_image"),
    },
    Action {
        name: "docker.network_ensure",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[NAME, SLUG, ENVIRONMENT],
        command: Command::Script(
            "if docker network inspect -- \"$1\" >/dev/null 2>&1; then echo exists; else \
             docker network create --label \"dev.veltrix.project=$2\" --label \"dev.veltrix.environment=$3\" -- \"$1\" >/dev/null && echo created; fi",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.volume_ensure",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[NAME, SLUG, ENVIRONMENT],
        command: Command::Script(
            "if docker volume inspect -- \"$1\" >/dev/null 2>&1; then echo exists; else \
             docker volume create --label \"dev.veltrix.project=$2\" --label \"dev.veltrix.environment=$3\" -- \"$1\" >/dev/null && echo created; fi",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "docker.pull_missing",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[IMAGE],
        command: Command::Script(
            "if docker image inspect -- \"$1\" >/dev/null 2>&1; then echo exists; else docker pull --quiet -- \"$1\" >/dev/null && echo pulled; fi",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    },
    Action {
        name: "services.up",
        class: Class::Change,
        sudo: Sudo::Never,
        params: &[
            PATH,
            Param {
                name: "definition",
                kind: ParamKind::Choice(&["changed", "unchanged"]),
            },
        ],
        command: Command::Script(
            // An unchanged definition never recreates a container, whatever Compose thinks of it.
            "export COMPOSE_ANSI=never COMPOSE_PROGRESS=plain COMPOSE_IGNORE_ORPHANS=1; \
             if [ \"$2\" = changed ]; then docker compose --file \"$1\" up --detach; \
             else docker compose --file \"$1\" up --detach --no-recreate; fi",
        ),
        stdin: false,
        input: None,
        idempotent: true,
        verify: Some("docker.project_containers"),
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
    /// A release transfer the user started (E28-02): it only adds files under the app root's
    /// `transfer/` folder and loads and tags an image, never touching the running app.
    Transfer([u8; 16]),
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

fn ident_ok(s: &str, max: usize) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= max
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
            ParamKind::Ident | ParamKind::Name => {
                let max = if p.kind == ParamKind::Name { 200 } else { 63 };
                let s = v.as_str().filter(|s| ident_ok(s, max)).ok_or_else(|| {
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
            ParamKind::ImageRef => {
                let s = v.as_str().filter(|s| image_ref_ok(s)).ok_or_else(|| {
                    invalid(
                        name,
                        format!(
                            "{} must be an image pinned by digest (name@sha256:…)",
                            p.name
                        ),
                    )
                })?;
                s.to_owned()
            }
            ParamKind::Digest => {
                let s = v
                    .as_str()
                    .filter(|s| digest_ok(s))
                    .ok_or_else(|| invalid(name, format!("{} must be sha256:<64 hex>", p.name)))?;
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

/// Runs stdin action `name` (no sudo) with content streamed from `source` from its current
/// position: `on_sent` gets the bytes sent so far. Used for transfers (E28-02).
pub async fn run_streaming(
    conn: &Connection,
    ctx: &mut Context,
    name: &str,
    params: &Map<String, Value>,
    source: &mut (dyn tokio::io::AsyncRead + Unpin + Send),
    on_sent: &mut (dyn FnMut(u64) + Send),
    token: &crate::cancel::CancelToken,
) -> Result<Outcome, RpcError> {
    let (_, argv, sudo) = prepare(ctx, name, params, false, true)?;
    if sudo {
        return Err(invalid(name, "a streamed action can't use sudo"));
    }
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let out = conn.exec_stream(&refs, source, on_sent, token).await?;
    let raw = String::from_utf8_lossy(&out.stderr).into_owned();
    let stderr = match &ctx.secrets {
        Some(set) => set.mask(&raw),
        None => raw,
    };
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
