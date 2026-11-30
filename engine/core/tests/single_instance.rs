//! E03-01 acceptance: `veltrix-engine serve` takes `engine.lock`; a second instance exits 3;
//! `engine.json` is written atomically and owner-only; `<data>` and `<run>` are owner-only.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const ENGINE: &str = env!("CARGO_BIN_EXE_veltrix-engine");

struct Home(PathBuf);

impl Home {
    fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!("veltrix-it-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }

    /// `<data>` and `<run>` for this fake home, matching Engine Spec §3.2.
    fn data(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.0.join("Library/Application Support/dev.veltrix")
        } else if cfg!(windows) {
            self.0.join("Veltrix")
        } else {
            self.0.join("data/veltrix")
        }
    }

    fn run(&self) -> PathBuf {
        self.data().join("run")
    }

    fn command(&self) -> Command {
        let mut c = Command::new(ENGINE);
        c.arg("serve")
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        if cfg!(windows) {
            // Windows needs these to start a process at all.
            for k in ["SystemRoot", "SYSTEMROOT", "windir", "PATH"] {
                if let Some(v) = std::env::var_os(k) {
                    c.env(k, v);
                }
            }
            c.env("LOCALAPPDATA", &self.0);
        } else {
            c.env("HOME", &self.0);
            c.env("XDG_DATA_HOME", self.0.join("data"));
            c.env("XDG_STATE_HOME", self.0.join("state"));
            // No XDG_RUNTIME_DIR: <run> falls back to <data>/run.
        }
        c
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Engine(Child);

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for_info(path: &Path, pid: u32) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(text) = std::fs::read_to_string(path)
            && text.contains(&format!("\"pid\": {pid},"))
        {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "engine.json for PID {pid} did not appear"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_exit(mut child: Child) -> (i32, String) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            let mut err = String::new();
            use std::io::Read;
            child
                .stderr
                .take()
                .unwrap()
                .read_to_string(&mut err)
                .unwrap();
            return (status.code().unwrap_or(-1), err);
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("second engine did not exit");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn single_instance_per_user() {
    let home = Home::new("single");

    // First engine starts and writes engine.json.
    let first = Engine(home.command().spawn().unwrap());
    let info_path = home.run().join("engine.json");
    let info = wait_for_info(&info_path, first.0.id());
    assert!(info.contains("\"protocol\": { \"min\": \"1.0\", \"max\": \"1.0\" }"));
    assert!(info.contains("\"started_at\": \""));

    // A second engine for the same user exits with code 3 and leaves engine.json alone.
    let (code, err) = wait_exit(home.command().spawn().unwrap());
    assert_eq!(code, 3, "stderr: {err}");
    assert!(err.contains("already running"), "stderr: {err}");
    assert_eq!(std::fs::read_to_string(&info_path).unwrap(), info);

    // No temporary files are left next to engine.json.
    let mut names: Vec<String> = std::fs::read_dir(home.run())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["engine.json", "engine.lock"]);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&home.data()), 0o700);
        assert_eq!(mode(&home.run()), 0o700);
        assert_eq!(mode(&info_path), 0o600);
        assert_eq!(mode(&home.run().join("engine.lock")), 0o600);
    }

    // When the first engine dies (here: killed, as in a crash), the lock is released and a new
    // engine starts and replaces engine.json.
    drop(first);
    let third = Engine(home.command().spawn().unwrap());
    wait_for_info(&info_path, third.0.id());
}

#[cfg(unix)]
#[test]
fn data_dir_owned_by_someone_else_or_symlinked_is_refused() {
    // We can't create a directory owned by another user without root, so check the symlink case,
    // which takes the same refusal path.
    let home = Home::new("symlink");
    let elsewhere = home.0.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let data = home.data();
    std::fs::create_dir_all(data.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &data).unwrap();
    let (code, err) = wait_exit(home.command().spawn().unwrap());
    assert_eq!(code, 1, "stderr: {err}");
    assert!(err.contains("data directory"), "stderr: {err}");
}

#[test]
fn missing_environment_is_a_startup_failure() {
    let mut c = Command::new(ENGINE);
    c.arg("serve").env_clear().stderr(Stdio::piped());
    if cfg!(windows) {
        for k in ["SystemRoot", "SYSTEMROOT", "windir", "PATH"] {
            if let Some(v) = std::env::var_os(k) {
                c.env(k, v);
            }
        }
    }
    let (code, err) = wait_exit(c.spawn().unwrap());
    assert_eq!(code, 1, "stderr: {err}");
}
