//! Renders what the Laravel build-and-boot CI job needs for one golden fixture (E15-07, owner
//! decisions 2026-12-10). Not shipped.
//!
//! `laravel_boot <fixture dir> <app dir> <server dir> <rid> <port>`:
//! - takes the template inputs from the fixture's `expected.json` (what discovery proposes for
//!   this kind of app) and its images from `fixtures/laravel/boot-images.json`;
//! - writes the Dockerfile and `.dockerignore` into the app (E15-04);
//! - writes `services/compose.yaml` and `releases/<rid>/compose.yaml` into the server folder,
//!   the release publishing web on `127.0.0.1:<port>` like a local environment (E15-05);
//! - writes `env/services.env` and `env/<rid>.env` with throwaway credentials and `APP_KEY`, plus
//!   the fixture's `boot.json` settings.
//!
//! Project `golden`, environment `ci`: the network is `golden-ci`, the volumes `golden-ci-*`.

// A CI tool: any failure should stop the job loudly, so panicking is the error handling.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;
use veltrix_core::templates::compose::{
    self, AppService, ReleaseInputs, Scheduler, SchedulerMode, Service, ServicesInputs, Worker,
};
use veltrix_core::templates::laravel::{self, Frontend, Inputs, PackageManager};
use veltrix_core::templates::{Generated, Image};

const PROJECT: &str = "golden";
const ENVIRONMENT: &str = "ci";

fn read_json(p: &Path) -> Value {
    let bytes = std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn write(root: &Path, g: &Generated) {
    for f in &g.files {
        let p = root.join(&f.path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, &f.contents).unwrap();
    }
}

fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .expect("/dev/urandom");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = u32::from(c[0]) << 16
            | u32::from(*c.get(1).unwrap_or(&0)) << 8
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, fixture, app, server, rid, port] = args.as_slice() else {
        eprintln!("usage: laravel_boot <fixture dir> <app dir> <server dir> <rid> <port>");
        std::process::exit(2);
    };
    let fixture = PathBuf::from(fixture);
    let (app, server) = (PathBuf::from(app), PathBuf::from(server));
    let port: u16 = port.parse().expect("a port");
    let fields = read_json(&fixture.join("expected.json"))["fields"].clone();
    let boot = read_json(&fixture.join("boot.json"));
    let images = read_json(&fixture.join("../laravel/boot-images.json"));
    let image = |id: &str| Image::from_catalogue(&images, id).unwrap_or_else(|| panic!("{id}"));

    // The Dockerfile, from the proposed fields.
    let services: Vec<Value> = fields["services"].as_array().cloned().unwrap_or_default();
    let sqlite = services.iter().any(|s| s["engine"] == "sqlite");
    // The package manager discovery proposes (E16-01).
    let manager = match (
        fields["package_managers.node"].as_str(),
        fields["package_managers.node.yarn"].as_str(),
    ) {
        (Some("pnpm"), _) => PackageManager::Pnpm,
        (Some("yarn"), Some("berry")) => PackageManager::YarnBerry,
        (Some("yarn"), _) => PackageManager::Yarn,
        _ => PackageManager::Npm,
    };
    let frontend = fields["build.frontend.script"]
        .as_str()
        .map(|script| Frontend {
            manager,
            node: image("catalogue:node-24"),
            script: script.to_owned(),
        });
    let health = fields["processes.web"]["health_check"]["path"]
        .as_str()
        .unwrap_or("/up")
        .to_owned();
    let inputs = Inputs {
        php_extensions: strings(&fields["php_extensions"]),
        frontend,
        health_path: health.clone(),
        sqlite,
        storage_link: fields["build.storage_link"] == true,
        ..Inputs::new(
            PROJECT,
            image("catalogue:frankenphp-1-php8.4"),
            image("catalogue:composer-2"),
            image("catalogue:php-extension-installer-2"),
        )
    };
    write(&app, &laravel::generate(&inputs).expect("the Dockerfile"));

    // The services project.
    let managed: Vec<&Value> = services.iter().filter(|s| s["managed"] == true).collect();
    let svc_inputs = ServicesInputs {
        project: PROJECT.into(),
        environment: ENVIRONMENT.into(),
        services: managed
            .iter()
            .map(|s| {
                let engine = s["engine"].as_str().unwrap();
                let id = match engine {
                    "mysql" => "catalogue:mysql-8.4",
                    "postgresql" => "catalogue:postgresql-17",
                    "redis" => "catalogue:redis-7.4",
                    other => panic!("no boot image for {other}"),
                };
                Service {
                    name: s["name"].as_str().unwrap().into(),
                    engine: engine.into(),
                    image: image(id),
                }
            })
            .collect(),
    };
    write(&server, &compose::services(&svc_inputs).expect("services"));

    // The release.
    let workers = fields["processes.workers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|w| Worker {
            name: w["name"].as_str().unwrap().into(),
            command: strings(&w["command"]),
            count: w["count"].as_u64().unwrap_or(1) as u32,
            stop_grace: "30s".into(),
        })
        .collect();
    let scheduler = fields["processes.scheduler"]
        .get("command")
        .map(|c| Scheduler {
            mode: if fields["processes.scheduler"]["mode"] == "cron" {
                SchedulerMode::Cron
            } else {
                SchedulerMode::Process
            },
            command: strings(c),
        });
    let release = ReleaseInputs {
        health: compose::Health {
            path: health,
            ..compose::Health::default()
        },
        workers,
        scheduler,
        services: services
            .iter()
            .map(|s| AppService {
                name: s["name"].as_str().unwrap().into(),
                engine: s["engine"].as_str().unwrap().into(),
                managed: s["managed"] == true,
            })
            .collect(),
        sqlite,
        memory_mb: Some(512),
        local_port: Some(port),
        ..ReleaseInputs::new(PROJECT, ENVIRONMENT, rid)
    };
    write(
        &server,
        &compose::laravel_release(&release).expect("release"),
    );

    // Env files: throwaway credentials, never printed.
    let password = random_hex(16);
    let app_values = [
        ("DB_DATABASE", "app".to_owned()),
        ("DB_USERNAME", "app".to_owned()),
        ("DB_PASSWORD", password.clone()),
        ("DB_ROOT_PASSWORD", random_hex(16)),
    ];
    let mut services_env = String::new();
    for s in &managed {
        for (var, from) in compose::credentials(s["engine"].as_str().unwrap()) {
            if let Some((_, v)) = app_values.iter().find(|(k, _)| *k == from) {
                services_env.push_str(&format!("{var}={v}\n"));
            }
        }
    }
    let key: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&random_hex(32)[i * 2..i * 2 + 2], 16).unwrap())
        .collect();
    let mut release_env = format!(
        "APP_KEY=base64:{}\nAPP_ENV=production\nAPP_DEBUG=false\nLOG_CHANNEL=stderr\n",
        base64(&key)
    );
    let driver = fields["services.primary_database"]
        .as_str()
        .unwrap_or("sqlite");
    release_env.push_str(&format!("DB_CONNECTION={driver}\n"));
    if driver != "sqlite" {
        for (k, v) in &app_values[..3] {
            release_env.push_str(&format!("{k}={v}\n"));
        }
    }
    for (k, v) in boot["env"].as_object().into_iter().flatten() {
        release_env.push_str(&format!("{k}={}\n", v.as_str().unwrap_or_default()));
    }
    let env = server.join("env");
    std::fs::create_dir_all(&env).unwrap();
    std::fs::write(env.join("services.env"), services_env).unwrap();
    std::fs::write(env.join(format!("{rid}.env")), release_env).unwrap();

    // What the script needs: the volumes to create.
    let mut volumes = vec![format!("{PROJECT}-{ENVIRONMENT}-storage")];
    if sqlite {
        volumes.push(format!("{PROJECT}-{ENVIRONMENT}-sqlite"));
    }
    for s in &managed {
        volumes.push(format!(
            "{PROJECT}-{ENVIRONMENT}-{}-data",
            s["name"].as_str().unwrap()
        ));
    }
    println!("{}", volumes.join(" "));
}
