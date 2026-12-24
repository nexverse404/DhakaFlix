//! Headless diagnostics mode (`dhakaflix --diagnostics`).
//!
//! Reports whether libvlc can be loaded and which BDIX servers answer.
//! It does not open a window, so it also works on machines without OpenGL.

use crate::player::vlc::{VlcApi, expected_library_path};

/// Runs the checks, prints a short report and returns a process exit code:
/// 0 when libvlc loads and at least one mirror answers, 1 when libvlc is
/// missing, 2 when no mirror is reachable.
pub fn run() -> i32 {
    println!("DhakaFlix diagnostics");

    let mut vlc_ok = false;
    match VlcApi::load_with_source() {
        Ok((api, source)) => {
            println!("libvlc: OK");
            println!("  library: {source}");
            println!("  version: {}", api.version());
            vlc_ok = true;
        }
        Err(error) => {
            println!("libvlc: MISSING");
            println!("  {error}");
            if let Some(path) = expected_library_path() {
                let state = if path.is_file() { "file exists but could not be loaded" } else { "file is missing" };
                println!("  expected file: {} ({state})", path.display());
            }
            println!("  On Windows, run the DhakaFlix setup installer again to restore the bundled VLC files.");
            println!("  Otherwise set DHAKAFLIX_VLC_LIB to a libvlc library file.");
        }
    }

    println!("BDIX servers on {}1-254:", crate::servers::HOST_PREFIX);
    let ips = crate::servers::discover();
    let reachable = ips.len();
    if ips.is_empty() {
        println!("  no DhakaFlix server answered");
    } else {
        for ip in &ips {
            println!("  Flix {ip}: reachable ({}{ip}/DHAKA-FLIX-{ip}/)", crate::servers::HOST_PREFIX);
        }
    }
    println!("Summary: libvlc {}, {reachable} servers reachable", if vlc_ok { "loaded" } else { "missing" });

    if !vlc_ok {
        1
    } else if reachable == 0 {
        2
    } else {
        0
    }
}

/// On Windows the release binary is a GUI-subsystem app, so a terminal launch
/// needs to attach to the parent console before the first print.
#[cfg(target_os = "windows")]
pub fn attach_parent_console() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    // SAFETY: documented Win32 call with no pointers or lifetime concerns.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn attach_parent_console() {}
