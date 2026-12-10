//! Renders what the Node.js build-and-boot CI job needs for one golden fixture (E16-07, owner
//! decisions 2026-12-10). Not shipped.
//!
//! `node_boot <fixture dir> <app dir> <server dir> <rid> <port>`:
//! - takes the template inputs from the fixture's `expected.json` (what discovery proposes) and
//!   its images from `fixtures/laravel/boot-images.json`;
//! - writes the Dockerfile and `.dockerignore` into the app (E16-05);
//! - writes `services/compose.yaml` and `releases/<rid>/compose.yaml`, the release publishing web
//!   on `127.0.0.1:<port>` (E16-05);
//! - writes `env/services.env` and `env/<rid>.env` with throwaway credentials (the release's
//!   `DATABASE_URL` included), plus `boot.json`'s settings;
//! - prints the kind (`server`, `nextjs`, `nuxt`), the volumes to create, and the release task's
//!   command as JSON, one per line.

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

use serde_json::{Value, json};
use veltrix_core::templates::compose::{
    self, AppService, ReleaseInputs, Service, ServicesInputs, Worker,
};
use veltrix_core::templates::laravel::PackageManager;
use veltrix_core::templates::node::{self, Inputs, Kind};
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
        eprintln!("usage: node_boot <fixture dir> <app dir> <server dir> <rid> <port>");
        std::process::exit(2);
    };
    let fixture = PathBuf::from(fixture);
    let (app, server) = (PathBuf::from(app), PathBuf::from(server));
    let local_port: u16 = port.parse().expect("a port");
    let fields = read_json(&fixture.join("expected.json"))["fields"].clone();
    let boot = read_json(&fixture.join("boot.json"));
    let images = read_json(&fixture.join("../laravel/boot-images.json"));
    let image = |id: &str| Image::from_catalogue(&images, id).unwrap_or_else(|| panic!("{id}"));

    let kind = match fields["framework"].as_str() {
        Some("nextjs") => Kind::Nextjs,
        Some("nuxt") => Kind::Nuxt,
        _ => Kind::Server,
    };
    let manager = match (
        fields["package_managers.node"].as_str(),
        fields["package_managers.node.yarn"].as_str(),
    ) {
        (Some("pnpm"), _) => PackageManager::Pnpm,
        (Some("yarn"), Some("berry")) => PackageManager::YarnBerry,
        (Some("yarn"), _) => PackageManager::Yarn,
        _ => PackageManager::Npm,
    };
    let web = &fields["processes.web"];
    let app_port = web["port"].as_u64().unwrap_or(3000) as u16;
    let health = web["health_check"]["path"]
        .as_str()
        .unwrap_or("/")
        .to_owned();
    let services: Vec<Value> = fields["services"].as_array().cloned().unwrap_or_default();
    let sqlite = services.iter().any(|s| s["engine"] == "sqlite");
    let migrate = fields["processes.release_tasks"][0]["command"].clone();
    let inputs = Inputs {
        manager,
        build_script: fields["build.script"].as_str().map(str::to_owned),
        command: strings(&web["command"]),
        health_path: health.clone(),
        // A migration release task needs its CLI, often a development dependency.
        prune: migrate.is_null(),
        sqlite,
        ..Inputs::new(PROJECT, kind, image("catalogue:node-24"), app_port)
    };
    write(&app, &node::generate(&inputs).expect("the Dockerfile"));

    // Services.
    let managed: Vec<&Value> = services.iter().filter(|s| s["managed"] == true).collect();
    let svc = ServicesInputs {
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
    write(&server, &compose::services(&svc).expect("services"));

    // The release.
    let release = ReleaseInputs {
        health: compose::Health {
            path: health,
            ..compose::Health::default()
        },
        workers: fields["processes.workers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|w| w.get("command").is_some())
            .map(|w| Worker {
                name: w["name"].as_str().unwrap().into(),
                command: strings(&w["command"]),
                count: 1,
                stop_grace: "30s".into(),
            })
            .collect(),
        services: services
            .iter()
            .map(|s| AppService {
                name: s["name"].as_str().unwrap().into(),
                engine: s["engine"].as_str().unwrap().into(),
                managed: s["managed"] == true,
            })
            .collect(),
        sqlite,
        memory_mb: Some(1024),
        local_port: Some(local_port),
        port: app_port,
        ..ReleaseInputs::new(PROJECT, ENVIRONMENT, rid)
    };
    write(&server, &compose::node_release(&release).expect("release"));

    // Env files: throwaway credentials, never printed.
    let password = random_hex(16);
    let values = [
        ("DB_DATABASE", "app".to_owned()),
        ("DB_USERNAME", "app".to_owned()),
        ("DB_PASSWORD", password.clone()),
        ("DB_ROOT_PASSWORD", random_hex(16)),
    ];
    let mut services_env = String::new();
    let mut release_env = String::new();
    for s in &managed {
        let engine = s["engine"].as_str().unwrap();
        for (var, from) in compose::credentials(engine) {
            if let Some((_, v)) = values.iter().find(|(k, _)| *k == from) {
                services_env.push_str(&format!("{var}={v}\n"));
            }
        }
        // The database's URL carries its credentials: the env file holds it (Deployment §20).
        let name = s["name"].as_str().unwrap();
        match engine {
            "postgresql" => release_env.push_str(&format!(
                "DATABASE_URL=postgresql://app:{password}@{name}:5432/app\n"
            )),
            "mysql" | "mariadb" => release_env.push_str(&format!(
                "DATABASE_URL=mysql://app:{password}@{name}:3306/app\n"
            )),
            _ => {}
        }
    }
    for (k, v) in boot["env"].as_object().into_iter().flatten() {
        release_env.push_str(&format!("{k}={}\n", v.as_str().unwrap_or_default()));
    }
    let env = server.join("env");
    std::fs::create_dir_all(&env).unwrap();
    std::fs::write(env.join("services.env"), services_env).unwrap();
    std::fs::write(env.join(format!("{rid}.env")), release_env).unwrap();

    let mut volumes = Vec::new();
    if sqlite {
        volumes.push(format!("{PROJECT}-{ENVIRONMENT}-sqlite"));
    }
    for s in &managed {
        volumes.push(format!(
            "{PROJECT}-{ENVIRONMENT}-{}-data",
            s["name"].as_str().unwrap()
        ));
    }
    let kind = match kind {
        Kind::Server => "server",
        Kind::Nextjs => "nextjs",
        Kind::Nuxt => "nuxt",
    };
    println!("{kind}");
    println!("{}", volumes.join(" "));
    println!(
        "{}",
        if migrate.is_null() {
            json!([])
        } else {
            migrate
        }
    );
}
