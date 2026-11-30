//! OS shutdown signals (Engine Spec §3.4): treated as *cancel safely* with the 20 s budget.
//!
//! - **Unix:** `SIGTERM` (logout, system shutdown, service stop), `SIGINT`, `SIGHUP`.
//! - **Windows:** console control events (close, logoff, shutdown, Ctrl+C, Ctrl+Break). These
//!   reach processes that have a console. A windowless sidecar needs a hidden window for
//!   `WM_QUERYENDSESSION`, which comes with the desktop launch (E03-03).

use std::io;

/// Waits for the first shutdown signal and returns its name.
pub async fn shutdown_signal() -> io::Result<&'static str> {
    imp::wait().await
}

#[cfg(unix)]
mod imp {
    use std::io;
    use tokio::signal::unix::{SignalKind, signal};

    pub async fn wait() -> io::Result<&'static str> {
        let mut term = signal(SignalKind::terminate())?;
        let mut int = signal(SignalKind::interrupt())?;
        let mut hup = signal(SignalKind::hangup())?;
        Ok(tokio::select! {
            _ = term.recv() => "SIGTERM",
            _ = int.recv() => "SIGINT",
            _ = hup.recv() => "SIGHUP",
        })
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use tokio::signal::windows;

    pub async fn wait() -> io::Result<&'static str> {
        let mut close = windows::ctrl_close()?;
        let mut logoff = windows::ctrl_logoff()?;
        let mut shutdown = windows::ctrl_shutdown()?;
        let mut c = windows::ctrl_c()?;
        let mut brk = windows::ctrl_break()?;
        Ok(tokio::select! {
            _ = close.recv() => "CTRL_CLOSE",
            _ = logoff.recv() => "CTRL_LOGOFF",
            _ = shutdown.recv() => "CTRL_SHUTDOWN",
            _ = c.recv() => "CTRL_C",
            _ = brk.recv() => "CTRL_BREAK",
        })
    }
}
