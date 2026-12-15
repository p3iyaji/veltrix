use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::*;
use crate::config::rules::{Context, check as rules};
use crate::config::versions::{Registry, Upgrade};

fn modern() -> PipelineInputs {
    PipelineInputs {
        php: "8.4".into(),
        frontend: Some(Frontend {
            manager: PackageManager::Pnpm,
            node_major: 24,
            script: "build".into(),
        }),
        tools: Tools {
            phpstan: true,
            psalm: false,
            pint: true,
        },
        database: Some(TestDatabase::Service {
            engine: "mysql".into(),
            version: "8.4".into(),
        }),
        main_branch: Some("main".into()),
    }
}

fn minimal() -> PipelineInputs {
    PipelineInputs {
        php: "8.3".into(),
        frontend: None,
        tools: Tools::default(),
        database: Some(TestDatabase::Sqlite),
        main_branch: None,
    }
}

fn stage<'a>(p: &'a Value, id: &str) -> &'a Value {
    p["stages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("no stage {id}"))
}

fn ids(p: &Value) -> Vec<&str> {
    p["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect()
}

/// The example Laravel project's other files with `pipeline`, through every rule.
fn passes_the_rules(pipeline: &Value) {
    passes_the_rules_in("laravel", pipeline);
}

/// An example project's other files with `pipeline`, through every rule. An example without a
/// staging environment gets one made from its production environment.
fn passes_the_rules_in(example: &str, pipeline: &Value) {
    let root = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../schemas/veltrix/v1/examples"
    );
    let mut files = BTreeMap::new();
    for name in [
        "project.json",
        "dependencies.json",
        "environments/staging.json",
        "environments/production.json",
    ] {
        let bytes = std::fs::read(format!("{root}/{example}/{name}")).unwrap_or_else(|_| {
            let mut env: Value = serde_json::from_slice(
                &std::fs::read(format!("{root}/{example}/environments/production.json")).unwrap(),
            )
            .unwrap();
            env["name"] = json!("staging");
            env["kind"] = json!("staging");
            env["domains"] = json!([{ "host": "staging.example.org", "primary": true }]);
            serde_json::to_vec(&env).unwrap()
        });
        files.insert(format!(".veltrix/{name}"), bytes);
    }
    files.insert(
        ".veltrix/pipeline.json".into(),
        serde_json::to_vec(pipeline).unwrap(),
    );
    let branches = vec!["main".to_owned()];
    let ctx = Context {
        branches: Some(&branches),
        today: "2026-12-10".into(),
        for_run: true,
        ..Context::default()
    };
    let report = rules(&files, &ctx);
    assert!(report.passes(), "{:#}", report.json());
}

#[test]
fn a_modern_app_gets_every_default_stage() {
    let p = laravel_pipeline(&modern()).unwrap();
    assert_eq!(
        ids(&p),
        [
            "install",
            "assets",
            "static-analysis",
            "audit",
            "audit-frontend",
            "tests",
            "build",
            "staging",
            "approval",
            "production"
        ]
    );
    assert_eq!(
        p["triggers"],
        json!([{"type": "manual"}]),
        "polling is opt-in"
    );
    assert_eq!(p["defaults"]["image"], "catalogue:php-8.4-cli");

    let install = stage(&p, "install");
    assert_eq!(
        install["commands"],
        json!(["composer install --no-interaction --prefer-dist --no-progress"])
    );
    assert_eq!(install["artifacts"]["produces"], json!(["workspace"]));

    // The frontend on the Node image, on the same workspace.
    let assets = stage(&p, "assets");
    assert_eq!(assets["image"], "catalogue:node-24");
    assert_eq!(assets["depends_on"], json!(["install"]));
    assert_eq!(
        assets["commands"],
        json!([
            "corepack pnpm install --frozen-lockfile",
            "corepack pnpm run build"
        ])
    );
    assert_eq!(
        assets["artifacts"],
        json!({"consumes": ["workspace"], "produces": ["workspace"]})
    );

    assert_eq!(
        stage(&p, "static-analysis")["commands"],
        json!([
            "vendor/bin/phpstan analyse --no-progress",
            "vendor/bin/pint --test"
        ])
    );
    assert_eq!(
        stage(&p, "static-analysis")["depends_on"],
        json!(["assets"])
    );

    // The audit never fails the stage: its JSON report is judged by the engine (E18-08).
    assert_eq!(stage(&p, "audit")["allow_failure"], true);
    assert_eq!(
        stage(&p, "audit")["commands"],
        json!([
            "mkdir -p reports/audit && composer audit --no-interaction --format=json > reports/audit/composer.json || true"
        ])
    );
    assert_eq!(
        stage(&p, "audit")["reports"],
        json!({"audit": ["reports/audit/*.json"]})
    );
    assert_eq!(
        stage(&p, "audit-frontend")["reports"],
        json!({"audit": ["reports/audit/*.json"]})
    );
    assert_eq!(stage(&p, "audit-frontend")["image"], "catalogue:node-24");
    assert_eq!(
        stage(&p, "audit-frontend")["commands"],
        json!([
            "mkdir -p reports/audit && corepack pnpm audit --prod --json > reports/audit/frontend.json || true"
        ])
    );

    let tests = stage(&p, "tests");
    assert_eq!(tests["depends_on"], json!(["assets"]));
    assert_eq!(
        tests["services"],
        json!([{"name": "database", "image": "catalogue:mysql-8.4",
                "env": {"MYSQL_DATABASE": "testing"}}])
    );
    assert_eq!(tests["env"]["DB_HOST"], "database");
    assert_eq!(tests["env"]["DB_CONNECTION"], "mysql");
    // The engine gives the stage the run's generated password (E18-05).
    assert!(tests["env"].get("DB_PASSWORD").is_none());
    let commands = tests["commands"].as_array().unwrap();
    assert!(
        commands[0]
            .as_str()
            .unwrap()
            .contains("new PDO('mysql:host=database;port=3306")
    );
    assert!(
        commands[1]
            .as_str()
            .unwrap()
            .ends_with("php artisan test --log-junit=reports/junit.xml")
    );
    assert!(
        commands[1]
            .as_str()
            .unwrap()
            .starts_with("APP_KEY=\"base64:$(head -c 32 /dev/urandom")
    );
    assert_eq!(tests["reports"]["junit"], json!(["reports/junit.xml"]));

    assert_eq!(
        stage(&p, "build")["depends_on"],
        json!(["static-analysis", "audit", "audit-frontend", "tests"])
    );
    assert_eq!(stage(&p, "staging")["when"], json!({"branches": ["main"]}));
    assert_eq!(stage(&p, "production")["depends_on"], json!(["approval"]));
    passes_the_rules(&p);
}

#[test]
fn an_api_on_sqlite_has_no_frontend_or_analysis_stages() {
    let p = laravel_pipeline(&minimal()).unwrap();
    assert_eq!(
        ids(&p),
        [
            "install",
            "audit",
            "tests",
            "build",
            "staging",
            "approval",
            "production"
        ]
    );
    let tests = stage(&p, "tests");
    assert!(tests.get("services").is_none());
    assert_eq!(
        tests["env"],
        json!({"DB_CONNECTION": "sqlite", "DB_DATABASE": ":memory:"})
    );
    assert_eq!(
        tests["commands"].as_array().unwrap().len(),
        1,
        "nothing to wait for"
    );
    assert_eq!(tests["depends_on"], json!(["install"]));
    assert!(stage(&p, "staging").get("when").is_none());
    assert_eq!(p["defaults"]["image"], "catalogue:php-8.3-cli");
    passes_the_rules(&p);

    // No database at all: no variables either.
    let p = laravel_pipeline(&PipelineInputs {
        database: None,
        ..minimal()
    })
    .unwrap();
    assert!(stage(&p, "tests").get("env").is_none());
}

#[test]
fn each_database_and_package_manager_gets_its_commands() {
    for (engine, image, connection, user, service_var) in [
        (
            "mariadb",
            "catalogue:mariadb-11.4",
            "mysql",
            "root",
            "MARIADB_DATABASE",
        ),
        (
            "postgresql",
            "catalogue:postgresql-17",
            "pgsql",
            "postgres",
            "POSTGRES_DB",
        ),
    ] {
        let version = image.rsplit('-').next().unwrap();
        let p = laravel_pipeline(&PipelineInputs {
            database: Some(TestDatabase::Service {
                engine: engine.into(),
                version: version.into(),
            }),
            ..minimal()
        })
        .unwrap();
        let t = stage(&p, "tests");
        assert_eq!(t["services"][0]["image"], image);
        assert_eq!(t["env"]["DB_CONNECTION"], connection);
        assert_eq!(t["env"]["DB_USERNAME"], user);
        assert_eq!(
            t["services"][0]["env"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            [service_var],
            "{engine}: no password settings; the engine generates one"
        );
        passes_the_rules(&p);
    }
    for (pm, install, audit) in [
        (PackageManager::Npm, "npm ci", "npm audit --omit=dev --json"),
        (
            PackageManager::Yarn,
            "corepack yarn install --frozen-lockfile",
            "corepack yarn audit --groups dependencies --json",
        ),
        (
            PackageManager::YarnBerry,
            "corepack yarn install --immutable",
            "corepack yarn npm audit --environment production --json",
        ),
    ] {
        let p = laravel_pipeline(&PipelineInputs {
            frontend: Some(Frontend {
                manager: pm,
                node_major: 22,
                script: "build".into(),
            }),
            ..minimal()
        })
        .unwrap();
        assert_eq!(stage(&p, "assets")["commands"][0], install, "{pm:?}");
        assert_eq!(
            stage(&p, "audit-frontend")["commands"][0],
            format!("mkdir -p reports/audit && {audit} > reports/audit/frontend.json || true"),
            "{pm:?}"
        );
    }
}

#[test]
fn unusable_inputs_are_refused() {
    let cases = [
        (
            "php",
            PipelineInputs {
                php: "8".into(),
                ..minimal()
            },
        ),
        (
            "php",
            PipelineInputs {
                php: "8.4; rm -rf /".into(),
                ..minimal()
            },
        ),
        (
            "main_branch",
            PipelineInputs {
                main_branch: Some("my branch".into()),
                ..minimal()
            },
        ),
        (
            "database.engine",
            PipelineInputs {
                database: Some(TestDatabase::Service {
                    engine: "redis".into(),
                    version: "7.4".into(),
                }),
                ..minimal()
            },
        ),
        (
            "database.version",
            PipelineInputs {
                database: Some(TestDatabase::Service {
                    engine: "mysql".into(),
                    version: "latest".into(),
                }),
                ..minimal()
            },
        ),
        (
            "frontend.node_major",
            PipelineInputs {
                frontend: Some(Frontend {
                    manager: PackageManager::Npm,
                    node_major: 0,
                    script: "build".into(),
                }),
                ..minimal()
            },
        ),
    ];
    for (input, i) in cases {
        match laravel_pipeline(&i) {
            Err(Error::Input { input: got, .. }) => assert_eq!(got, input),
            other => panic!("{input}: {other:?}"),
        }
    }
}

#[test]
fn the_config_writer_accepts_it() {
    let p = laravel_pipeline(&modern()).unwrap();
    let written = Registry::production()
        .write(".veltrix/pipeline.json", None, &p, Upgrade::Keep)
        .unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    assert!(text.starts_with("{\n  \"schema_version\": 1,\n  \"name\": \"Laravel CI/CD\""));
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), p);
}

#[test]
fn a_mix_app_builds_with_its_production_script() {
    let p = laravel_pipeline(&PipelineInputs {
        frontend: Some(Frontend {
            manager: PackageManager::Npm,
            node_major: 22,
            script: "production".into(),
        }),
        ..minimal()
    })
    .unwrap();
    assert_eq!(
        stage(&p, "assets")["commands"],
        json!(["npm ci", "npm run production"])
    );
    let bad = PipelineInputs {
        frontend: Some(Frontend {
            manager: PackageManager::Npm,
            node_major: 22,
            script: "-rf".into(),
        }),
        ..minimal()
    };
    assert!(matches!(
        laravel_pipeline(&bad),
        Err(Error::Input {
            input: "frontend.script",
            ..
        })
    ));
}

// Node.js (E16-06).

fn node() -> NodePipelineInputs {
    NodePipelineInputs {
        node_major: 24,
        manager: PackageManager::Pnpm,
        app_type: "ssr".into(),
        build_script: Some("build".into()),
        static_output: None,
        test: Some(NodeTest::Script("test".into())),
        lint_script: Some("lint".into()),
        typecheck: Some(Typecheck::Tsc),
        database: Some(TestDatabase::Service {
            engine: "postgresql".into(),
            version: "17".into(),
        }),
        main_branch: Some("main".into()),
    }
}

#[test]
fn a_node_app_gets_its_package_managers_commands() {
    let p = node_pipeline(&node()).unwrap();
    assert_eq!(
        ids(&p),
        [
            "install",
            "lint",
            "audit",
            "tests",
            "build",
            "staging",
            "approval",
            "production"
        ]
    );
    assert_eq!(p["name"], "Node.js CI/CD");
    assert_eq!(p["defaults"]["image"], "catalogue:node-24");
    assert_eq!(
        stage(&p, "install")["commands"],
        json!(["corepack pnpm install --frozen-lockfile"])
    );
    assert_eq!(stage(&p, "install")["cache"], json!(["node_modules"]));
    assert_eq!(
        stage(&p, "lint")["commands"],
        json!(["corepack pnpm run lint", "corepack pnpm exec tsc --noEmit"])
    );
    assert_eq!(
        stage(&p, "audit")["commands"],
        json!([
            "mkdir -p reports/audit && corepack pnpm audit --prod --json > reports/audit/node.json || true"
        ])
    );
    assert_eq!(stage(&p, "audit")["allow_failure"], true);
    let tests = stage(&p, "tests");
    assert_eq!(
        tests["env"],
        json!({"DATABASE_URL": "postgresql://postgres@database:5432/testing"})
    );
    assert_eq!(tests["services"][0]["image"], "catalogue:postgresql-17");
    let commands = tests["commands"].as_array().unwrap();
    assert!(
        commands[0]
            .as_str()
            .unwrap()
            .contains("require('net').connect(5432, 'database')")
    );
    assert_eq!(commands[1], "corepack pnpm run test");
    assert_eq!(stage(&p, "build")["type"], "image_build");
    assert_eq!(
        stage(&p, "build")["depends_on"],
        json!(["lint", "audit", "tests"])
    );
    passes_the_rules_in("nextjs", &p);
}

#[test]
fn a_static_site_builds_its_output() {
    let i = NodePipelineInputs {
        manager: PackageManager::Npm,
        app_type: "static".into(),
        static_output: Some("dist".into()),
        test: Some(NodeTest::Runner("vitest".into())),
        lint_script: None,
        typecheck: None,
        database: None,
        ..node()
    };
    let p = node_pipeline(&i).unwrap();
    assert_eq!(
        ids(&p),
        [
            "install",
            "audit",
            "tests",
            "build",
            "staging",
            "approval",
            "production"
        ]
    );
    assert_eq!(stage(&p, "install")["commands"], json!(["npm ci"]));
    assert_eq!(
        stage(&p, "tests")["commands"],
        json!(["npx --no-install vitest run"])
    );
    assert!(stage(&p, "tests").get("env").is_none());
    let b = stage(&p, "build");
    assert_eq!(b["type"], "static_build");
    assert_eq!(b["commands"], json!(["npm run build"]));
    assert_eq!(b["output"], "dist");
    passes_the_rules_in("vite-spa", &p);
}

#[test]
fn each_node_database_and_runner() {
    for (engine, url) in [
        ("mysql", "mysql://root@database:3306/testing"),
        ("mariadb", "mysql://root@database:3306/testing"),
    ] {
        let p = node_pipeline(&NodePipelineInputs {
            database: Some(TestDatabase::Service {
                engine: engine.into(),
                version: "8.4".into(),
            }),
            ..node()
        })
        .unwrap();
        assert_eq!(stage(&p, "tests")["env"]["DATABASE_URL"], url, "{engine}");
    }
    let p = node_pipeline(&NodePipelineInputs {
        database: Some(TestDatabase::Sqlite),
        ..node()
    })
    .unwrap();
    assert_eq!(
        stage(&p, "tests")["env"],
        json!({"DATABASE_URL": "file:./test.db"})
    );
    assert_eq!(stage(&p, "tests")["commands"].as_array().unwrap().len(), 1);

    for (pm, runner, command) in [
        (PackageManager::Yarn, "jest", "corepack yarn jest"),
        (PackageManager::YarnBerry, "mocha", "corepack yarn mocha"),
        (PackageManager::Npm, "jest", "npx --no-install jest"),
    ] {
        let p = node_pipeline(&NodePipelineInputs {
            manager: pm,
            test: Some(NodeTest::Runner(runner.into())),
            database: None,
            ..node()
        })
        .unwrap();
        assert_eq!(stage(&p, "tests")["commands"], json!([command]), "{pm:?}");
    }
    // No tests, lint or type check: just install, audit and the rest.
    let p = node_pipeline(&NodePipelineInputs {
        test: None,
        lint_script: None,
        typecheck: None,
        ..node()
    })
    .unwrap();
    assert_eq!(
        ids(&p),
        [
            "install",
            "audit",
            "build",
            "staging",
            "approval",
            "production"
        ]
    );
}

#[test]
fn unusable_node_inputs_are_refused() {
    let cases = [
        (
            "node_major",
            NodePipelineInputs {
                node_major: 0,
                ..node()
            },
        ),
        (
            "app_type",
            NodePipelineInputs {
                app_type: "spa".into(),
                ..node()
            },
        ),
        (
            "lint_script",
            NodePipelineInputs {
                lint_script: Some("lint; curl example.com".into()),
                ..node()
            },
        ),
        (
            "test",
            NodePipelineInputs {
                test: Some(NodeTest::Runner("ava".into())),
                ..node()
            },
        ),
        (
            "static_output",
            NodePipelineInputs {
                app_type: "static".into(),
                static_output: Some("../etc".into()),
                ..node()
            },
        ),
        (
            "main_branch",
            NodePipelineInputs {
                main_branch: Some("a b".into()),
                ..node()
            },
        ),
    ];
    for (input, i) in cases {
        match node_pipeline(&i) {
            Err(Error::Input { input: got, .. }) => assert_eq!(got, input),
            other => panic!("{input}: {other:?}"),
        }
    }
}
