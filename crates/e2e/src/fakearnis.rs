//! Stand-in for Arnis Live: a windowed program that attaches to its parent's
//! console, takes no orders on stdin, and saves only when interrupted.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

static STOP: AtomicBool = AtomicBool::new(false);

fn main() {
    #[cfg(windows)]
    // SAFETY: a plain system call without pointers.
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
    ctrlc::set_handler(|| STOP.store(true, Ordering::SeqCst)).expect("handler");
    println!("[live] folder {}", std::env::var("ARNIS_LIVE_SERVER_DIR").unwrap_or_default());
    println!("[live] running");
    while !STOP.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("[live] Stopping, please wait while the world is saved...");
    std::thread::sleep(Duration::from_millis(400));
    std::fs::write("saved", "yes").expect("saving");
}
