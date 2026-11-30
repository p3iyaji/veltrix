//! Windows: a windowless engine stops safely when the user logs off or the system shuts down
//! (Engine Spec §3.4; backlog E03-03). The test plays Windows' part: it sends the engine's hidden
//! window `WM_QUERYENDSESSION`, then `WM_ENDSESSION`.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
// The test talks to the window through Win32 calls; each block says why it is sound.
#![allow(unsafe_code)]

mod common;

use std::ptr::null_mut;
use std::time::{Duration, Instant};

use common::{Home, start_engine, wait_engine_exit};
use veltrix_core::os_signals::SESSION_WINDOW_CLASS;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ENDSESSION_LOGOFF, FindWindowExW, GetWindowThreadProcessId, PostMessageW, SMTO_ABORTIFHUNG,
    SendMessageTimeoutW, WM_ENDSESSION, WM_QUERYENDSESSION,
};

/// The engine's session window, found by class and owning process.
fn session_window(pid: u32) -> HWND {
    let class: Vec<u16> = SESSION_WINDOW_CLASS.encode_utf16().chain(Some(0)).collect();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let mut after: HWND = null_mut();
        loop {
            // SAFETY: `class` is NUL-terminated and outlives the call; null parent means
            // top-level windows; `after` is null or a window returned by the previous call.
            let hwnd =
                unsafe { FindWindowExW(null_mut(), after, class.as_ptr(), std::ptr::null()) };
            if hwnd.is_null() {
                break;
            }
            let mut owner = 0u32;
            // SAFETY: `hwnd` came from FindWindowExW; `owner` is a valid out-pointer.
            unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
            if owner == pid {
                return hwnd;
            }
            after = hwnd;
        }
        assert!(
            Instant::now() < deadline,
            "engine {pid} has no session window"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn logoff_stops_the_engine_safely() {
    let home = Home::new("session-end");
    let (mut engine, _endpoint) = start_engine(&home);
    let pid = engine.0.id();
    let hwnd = session_window(pid);

    let mut answer = 0usize;
    // SAFETY: `hwnd` is the engine's window; `answer` is a valid out-pointer. The timeout keeps
    // a hung engine from hanging the test.
    let sent = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_QUERYENDSESSION,
            0,
            ENDSESSION_LOGOFF as isize,
            SMTO_ABORTIFHUNG,
            5000,
            &mut answer,
        )
    };
    assert_ne!(sent, 0, "the session window answers");
    assert_eq!(answer, 1, "the engine agrees to end the session");
    assert!(
        wait_engine_exit(&mut engine, 1).is_none(),
        "asking doesn't stop it"
    );

    // SAFETY: posting a message to a window handle; Windows validates the handle.
    let posted = unsafe { PostMessageW(hwnd, WM_ENDSESSION, 1, ENDSESSION_LOGOFF as isize) };
    assert_ne!(posted, 0);
    assert_eq!(
        wait_engine_exit(&mut engine, 25),
        Some(0),
        "the engine stops safely and exits cleanly"
    );
    assert!(
        !home.run().join("engine.json").exists(),
        "a clean exit removes engine.json"
    );
}
