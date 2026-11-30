//! Spikes S2 and S4 on Windows (throwaway).
//!
//! S2  `pipe-server <name> <wait-secs>`: creates the engine pipe with a user-only DACL,
//!     first-instance and reject-remote flags; self-tests client PID/SID checks and
//!     first-instance protection; then waits for (and reports) any other connection.
//!     `pipe-client <name>`: tries to connect (used to test a different local user).
//! S4  `agent <private-key-file>`: serves an SSH agent (russh) on a named pipe, loads the key,
//!     then checks which OpenSSH clients can use it through SSH_AUTH_SOCK.
//! Prints `RESULT <test> <PASS|FAIL|INFO> <detail>`.

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only");
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    let a: Vec<String> = std::env::args().collect();
    rt.block_on(async {
        match a.get(1).map(String::as_str) {
            Some("pipe-server") => win::pipe_server(&a[2], a.get(3).and_then(|s| s.parse().ok()).unwrap_or(20)).await,
            Some("pipe-client") => win::pipe_client(&a[2]).await,
            Some("pipe-squat") => win::pipe_squat(&a[2]).await,
            #[cfg(feature = "agent")]
            Some("agent") => win::agent(&a[2]).await,
            _ => anyhow::bail!("usage: pipe-server <name> [secs] | pipe-client <name> | agent <keyfile>"),
        }
    })
}

#[cfg(windows)]
mod win {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::process::Command;
    use std::ptr::null_mut;
    use std::time::Duration;

    use anyhow::{Context, Result, bail};
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    fn r(test: &str, ok: Option<bool>, detail: impl AsRef<str>) {
        let st = match ok {
            Some(true) => "PASS",
            Some(false) => "FAIL",
            None => "INFO",
        };
        println!("RESULT {test} {st} {}", detail.as_ref());
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    /// String SID of the user owning a process handle.
    fn process_sid(process: HANDLE) -> Result<String> {
        unsafe {
            let mut token: HANDLE = null_mut();
            if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
                bail!("OpenProcessToken: {}", std::io::Error::last_os_error());
            }
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, null_mut(), 0, &mut len);
            let mut buf = vec![0u8; len as usize];
            let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
            CloseHandle(token);
            if ok == 0 {
                bail!("GetTokenInformation: {}", std::io::Error::last_os_error());
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut s: *mut u16 = null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut s) == 0 {
                bail!("ConvertSidToStringSidW");
            }
            let n = (0..).take_while(|&i| *s.add(i) != 0).count();
            let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
            LocalFree(s.cast());
            Ok(out)
        }
    }

    /// PID and user SID of the client connected to a pipe instance.
    fn client_identity(server: &NamedPipeServer) -> Result<(u32, String)> {
        unsafe {
            let mut pid = 0u32;
            if GetNamedPipeClientProcessId(server.as_raw_handle() as HANDLE, &mut pid) == 0 {
                bail!("GetNamedPipeClientProcessId: {}", std::io::Error::last_os_error());
            }
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                bail!("OpenProcess({pid}): {}", std::io::Error::last_os_error());
            }
            let sid = process_sid(h);
            CloseHandle(h);
            Ok((pid, sid?))
        }
    }

    /// Engine pipe: protected DACL granting only the current user and SYSTEM.
    fn create_engine_pipe(name: &str, first: bool, sid: &str) -> std::io::Result<NamedPipeServer> {
        let sddl = wide(&format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)"));
        let mut sd = null_mut();
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, null_mut()) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut sa = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let res = ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(name, (&mut sa as *mut SECURITY_ATTRIBUTES).cast());
            LocalFree(sd);
            res
        }
    }

    pub async fn pipe_server(name: &str, wait_secs: u64) -> Result<()> {
        let me = process_sid(unsafe { GetCurrentProcess() })?;
        r("s2-current-user", None, &me);

        // T1: same-user client (a child process) connects; we verify its PID and SID.
        let server = create_engine_pipe(name, true, &me).context("create first instance")?;
        let exe = std::env::current_exe()?;
        let child = Command::new(&exe).args(["pipe-client", name]).spawn()?;
        server.connect().await?;
        let (pid, sid) = client_identity(&server)?;
        r("s2-client-pid", Some(pid == child.id()), format!("client pid={pid} child pid={}", child.id()));
        r("s2-client-sid", Some(sid == me), format!("client sid={sid}"));

        // T2: while our instance exists, nobody (including us) can create a *first* instance.
        let squat = create_engine_pipe(name, true, &me);
        r("s2-first-instance-protection", Some(squat.is_err()),
          format!("second first-instance create: {:?}", squat.err().map(|e| e.to_string())));
        // The DACL also governs *adding* instances: the owner may (other users are tested separately).
        let extra = ServerOptions::new().create(name);
        r("s2-owner-can-add-instance", None, format!("{:?}", extra.as_ref().map(|_| "created").map_err(|e| e.to_string())));
        drop(extra);
        let holder = create_engine_pipe(name, false, &me).context("listening instance")?;
        let _keep = server; // the original instance stays open for the whole test

        // T3: wait for any other connection (the workflow tries as a different local user).
        println!("READY {name}");
        match tokio::time::timeout(Duration::from_secs(wait_secs), holder.connect()).await {
            Ok(Ok(())) => {
                let id = client_identity(&holder);
                r("s2-foreign-connection", Some(false), format!("a client connected: {id:?}"));
            }
            Ok(Err(e)) => r("s2-foreign-connection", None, format!("connect error: {e}")),
            Err(_) => r("s2-foreign-connection", Some(true), format!("no foreign connection within {wait_secs}s")),
        }
        Ok(())
    }

    /// Run as another user: try to add an instance to the engine pipe (name squatting).
    pub async fn pipe_squat(name: &str) -> Result<()> {
        match ServerOptions::new().create(name) {
            Ok(_s) => {
                println!("SQUAT created an instance of {name}");
                Ok(())
            }
            Err(e) => {
                println!("SQUAT refused: {e} (os error {:?})", e.raw_os_error());
                std::process::exit(2)
            }
        }
    }

    pub async fn pipe_client(name: &str) -> Result<()> {
        match ClientOptions::new().open(name) {
            Ok(_c) => {
                println!("CLIENT connected to {name}");
                tokio::time::sleep(Duration::from_millis(500)).await;
                Ok(())
            }
            Err(e) => {
                println!("CLIENT refused: {e} (os error {:?})", e.raw_os_error());
                std::process::exit(2)
            }
        }
    }

    #[cfg(feature = "agent")]
    pub async fn agent(keyfile: &str) -> Result<()> {
        use russh::keys::agent::client::AgentClient;
        let name = format!(r"\\.\pipe\veltrix-agent-{}", std::process::id());
        let first = ServerOptions::new().first_pipe_instance(true).create(&name)?;
        // A stream of connected pipe instances, as russh's agent server expects.
        let listener = Box::pin(futures::stream::unfold(Some(first), {
            let name = name.clone();
            move |state| {
                let name = name.clone();
                async move {
                    let server = state?;
                    let res = server.connect().await.map(|_| server);
                    let next = ServerOptions::new().create(&name).ok();
                    Some((res, next))
                }
            }
        }));
        tokio::spawn(russh::keys::agent::server::serve(listener, ()));

        let pem = std::fs::read_to_string(keyfile)?;
        let key = russh::keys::decode_secret_key(&pem, None)?;
        let mut client = AgentClient::connect_named_pipe(&name).await?;
        client.add_identity(&key, &[]).await?;
        let ids = client.request_identities().await?;
        r("s4-russh-client-over-pipe", Some(ids.len() == 1), format!("identities={}", ids.len()));
        // Move the private key file away, so signing can only succeed through the agent.
        std::fs::rename(keyfile, format!("{keyfile}.moved"))?;

        let pubfile = format!("{keyfile}.pub");
        let msg = std::env::temp_dir().join("s4-msg.txt");
        std::fs::write(&msg, b"veltrix s4 signing test")?;
        let clients = [
            ("windows-openssh", r"C:\Windows\System32\OpenSSH"),
            ("git-for-windows-openssh", r"C:\Program Files\Git\usr\bin"),
        ];
        for (label, dir) in clients {
            let ssh_add = format!(r"{dir}\ssh-add.exe");
            let keygen = format!(r"{dir}\ssh-keygen.exe");
            if !std::path::Path::new(&ssh_add).exists() {
                r(&format!("s4-{label}"), None, format!("{ssh_add} not present"));
                continue;
            }
            let list = Command::new(&ssh_add).arg("-l").env("SSH_AUTH_SOCK", &name).output()?;
            let out = String::from_utf8_lossy(&list.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&list.stderr).trim().to_string();
            r(&format!("s4-{label}-list"), Some(list.status.success() && out.contains("ED25519")),
              format!("status={} out={out} err={err}", list.status));
            let _ = std::fs::remove_file(msg.with_extension("txt.sig"));
            let sign = Command::new(&keygen)
                .args(["-Y", "sign", "-n", "veltrix", "-f", &pubfile])
                .arg(&msg)
                .env("SSH_AUTH_SOCK", &name)
                .output()?;
            let sig_ok = sign.status.success() && msg.with_extension("txt.sig").exists();
            r(&format!("s4-{label}-sign-via-agent"), Some(sig_ok),
              format!("status={} err={}", sign.status, String::from_utf8_lossy(&sign.stderr).trim()));
        }
        Ok(())
    }
}
