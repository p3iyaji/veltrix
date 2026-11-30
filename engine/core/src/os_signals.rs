//! OS shutdown signals (Engine Spec §3.4): treated as *cancel safely* with the 20 s budget.
//!
//! - **Unix:** `SIGTERM` (logout, system shutdown, service stop), `SIGINT`, `SIGHUP`.
//! - **Windows:** console control events (close, logoff, shutdown, Ctrl+C, Ctrl+Break), which
//!   reach processes that have a console, and `WM_ENDSESSION` for the windowless sidecar the
//!   desktop app starts (E03-03). For that, the engine owns a hidden top-level window of class
//!   [`SESSION_WINDOW_CLASS`]: it agrees to `WM_QUERYENDSESSION`, and on `WM_ENDSESSION` it
//!   starts *cancel safely* and holds the message until the engine has finished exiting, because
//!   Windows may end the process as soon as the message returns.

use std::io;

/// The hidden window's class name (Windows).
pub const SESSION_WINDOW_CLASS: &str = "VeltrixEngineSession";

/// Shutdown signals being listened for.
#[derive(Debug)]
pub struct ShutdownSignals(imp::Signals);

/// Starts listening for shutdown signals. Call before the engine becomes visible to clients
/// (before `engine.json` is written): from then on a signal means *cancel safely*, never the
/// default "terminate at once". Must be called inside the Tokio runtime.
pub fn listen() -> io::Result<ShutdownSignals> {
    imp::Signals::listen().map(ShutdownSignals)
}

impl ShutdownSignals {
    /// Waits for the first shutdown signal and returns its name.
    pub async fn recv(self) -> &'static str {
        self.0.recv().await
    }
}

/// Called once the engine has finished shutting down, just before the process exits. Releases a
/// held `WM_ENDSESSION` (Windows); does nothing elsewhere.
pub fn exit_complete() {
    #[cfg(windows)]
    imp::session::exit_complete();
}

#[cfg(unix)]
mod imp {
    use std::io;
    use tokio::signal::unix::{SignalKind, signal};

    use tokio::signal::unix::Signal;

    #[derive(Debug)]
    pub struct Signals {
        term: Signal,
        int: Signal,
        hup: Signal,
    }

    impl Signals {
        pub fn listen() -> io::Result<Self> {
            Ok(Self {
                term: signal(SignalKind::terminate())?,
                int: signal(SignalKind::interrupt())?,
                hup: signal(SignalKind::hangup())?,
            })
        }

        pub async fn recv(mut self) -> &'static str {
            tokio::select! {
                _ = self.term.recv() => "SIGTERM",
                _ = self.int.recv() => "SIGINT",
                _ = self.hup.recv() => "SIGHUP",
            }
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use tokio::signal::windows;

    use tokio::signal::windows::{CtrlBreak, CtrlC, CtrlClose, CtrlLogoff, CtrlShutdown};
    use tokio::sync::oneshot;

    #[derive(Debug)]
    pub struct Signals {
        close: CtrlClose,
        logoff: CtrlLogoff,
        shutdown: CtrlShutdown,
        c: CtrlC,
        brk: CtrlBreak,
        session_end: Option<oneshot::Receiver<()>>,
    }

    impl Signals {
        pub fn listen() -> io::Result<Self> {
            Ok(Self {
                close: windows::ctrl_close()?,
                logoff: windows::ctrl_logoff()?,
                shutdown: windows::ctrl_shutdown()?,
                c: windows::ctrl_c()?,
                brk: windows::ctrl_break()?,
                session_end: session::start(),
            })
        }

        pub async fn recv(mut self) -> &'static str {
            let session_end = async {
                if let Some(rx) = self.session_end.take()
                    && rx.await.is_ok()
                {
                    return;
                }
                // No window (it couldn't be created): only console events remain.
                std::future::pending::<()>().await;
            };
            tokio::select! {
                _ = self.close.recv() => "CTRL_CLOSE",
                _ = self.logoff.recv() => "CTRL_LOGOFF",
                _ = self.shutdown.recv() => "CTRL_SHUTDOWN",
                _ = self.c.recv() => "CTRL_C",
                _ = self.brk.recv() => "CTRL_BREAK",
                () = session_end => "WM_ENDSESSION",
            }
        }
    }

    /// The hidden session window.
    #[allow(unsafe_code)]
    pub mod session {
        use std::ptr::{null, null_mut};
        use std::sync::{Condvar, Mutex, OnceLock};
        use std::time::Duration;

        use tokio::sync::oneshot;
        use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW,
            TranslateMessage, WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW,
        };

        use super::super::SESSION_WINDOW_CLASS;
        use crate::lifecycle::SAFE_CANCEL_BUDGET;

        /// Longest a `WM_ENDSESSION` is held: the stop budget plus closing connections.
        const HOLD: Duration = SAFE_CANCEL_BUDGET.saturating_add(Duration::from_secs(5));

        struct Shared {
            notify: Mutex<Option<oneshot::Sender<()>>>,
            done: Mutex<bool>,
            done_cv: Condvar,
        }

        static SHARED: OnceLock<Shared> = OnceLock::new();

        /// Creates the window on its own thread. `None` if it already exists or failed.
        pub fn start() -> Option<oneshot::Receiver<()>> {
            let (tx, rx) = oneshot::channel();
            SHARED
                .set(Shared {
                    notify: Mutex::new(Some(tx)),
                    done: Mutex::new(false),
                    done_cv: Condvar::new(),
                })
                .ok()?;
            let spawned = std::thread::Builder::new()
                .name("session-window".into())
                .spawn(|| {
                    if let Err(e) = run_window() {
                        tracing::error!("can't create the session window: {e}");
                    }
                });
            spawned.ok().map(|_| rx)
        }

        pub fn exit_complete() {
            if let Some(s) = SHARED.get() {
                if let Ok(mut done) = s.done.lock() {
                    *done = true;
                }
                s.done_cv.notify_all();
            }
        }

        fn wide(s: &str) -> Vec<u16> {
            s.encode_utf16().chain(Some(0)).collect()
        }

        fn run_window() -> std::io::Result<()> {
            let class = wide(SESSION_WINDOW_CLASS);
            // SAFETY: plain Win32 window creation. `class` outlives every call that reads it
            // (the loop below never returns while the window exists), `wc` is fully
            // initialised, and `msg` is only written by GetMessageW before being read.
            unsafe {
                let instance = GetModuleHandleW(null());
                let wc = WNDCLASSW {
                    style: 0,
                    lpfnWndProc: Some(window_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: instance,
                    hIcon: null_mut(),
                    hCursor: null_mut(),
                    hbrBackground: null_mut(),
                    lpszMenuName: null(),
                    lpszClassName: class.as_ptr(),
                };
                if RegisterClassW(&wc) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // A top-level window (no parent, never shown): message-only windows don't
                // receive the session broadcasts.
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                );
                if hwnd.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            Ok(())
        }

        unsafe extern "system" fn window_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            match msg {
                // Agree: the engine stops safely rather than blocking the logoff or shutdown.
                WM_QUERYENDSESSION => 1,
                WM_ENDSESSION => {
                    if wparam != 0 {
                        session_ending();
                    }
                    0
                }
                // SAFETY: forwarding the arguments Windows gave us, unchanged.
                _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
            }
        }

        /// Starts *cancel safely* and waits until the engine reports it has exited (or the hold
        /// time runs out), so that Windows doesn't end the process mid-shutdown.
        fn session_ending() {
            let Some(s) = SHARED.get() else { return };
            if let Some(tx) = s.notify.lock().ok().and_then(|mut n| n.take()) {
                let _ = tx.send(());
            }
            if let Ok(done) = s.done.lock() {
                let _ = s.done_cv.wait_timeout_while(done, HOLD, |d| !*d);
            }
        }
    }
}
