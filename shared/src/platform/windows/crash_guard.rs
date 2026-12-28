//! Makes hidden controllers visible again when the app cannot do it itself. While something is
//! hidden, a second copy of this program waits for the app to die and then cleans up, and a one-time
//! sign-in entry covers a power cut, when that copy dies too.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use windows_registry::CURRENT_USER;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

use super::super::INSTANCE_NAME;
use super::create_hider;
use crate::engine::instance::SingleInstance;

const RUN_ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
const RUN_ONCE_VALUE: &str = "RsControllerRestore";
const GUARD: &str = "--guard";
const RESTORE: &str = "--restore";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static HELPER: Mutex<Option<Child>> = Mutex::new(None);
static PROBLEM: Mutex<Option<String>> = Mutex::new(None);

/// Why protection is incomplete. Conversion still works without it.
#[must_use]
pub fn problem() -> Option<String> {
    PROBLEM
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Called by the app just before it hides something and after everything is visible again.
pub fn protect(hiding: bool) {
    let at_sign_in = restore_at_sign_in(hiding);
    let helper = if hiding {
        start_helper()
    } else {
        stop_helper()
    };
    *PROBLEM.lock().unwrap_or_else(PoisonError::into_inner) = at_sign_in.and(helper).err();
}

/// Runs the clean-up instead of the app if that is what the arguments ask for.
#[must_use]
pub fn run_maintenance(args: &[String], data_dir: &Path) -> bool {
    match args {
        [guard, id] if guard == GUARD => wait_for_exit(id),
        [restore] if restore == RESTORE => {}
        _ => return false,
    }
    let create = || {
        create_hider(
            data_dir,
            Box::new(|hiding| {
                let _ = restore_at_sign_in(hiding);
            }),
        )
    };
    let restored = SingleInstance::new(INSTANCE_NAME).restore_after_crash(
        create,
        Duration::from_secs(120),
        Duration::from_secs(1),
    );
    if !restored {
        // Windows removes the entry before running it, so an unfinished clean-up has to ask again.
        let _ = restore_at_sign_in(true);
    }
    true
}

fn start_helper() -> Result<(), String> {
    let mut helper = HELPER.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(child) = helper.as_mut()
        && matches!(child.try_wait(), Ok(None))
    {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let child = Command::new(exe)
        .args([GUARD, &std::process::id().to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    *helper = Some(child);
    Ok(())
}

fn stop_helper() -> Result<(), String> {
    if let Some(mut child) = HELPER.lock().unwrap_or_else(PoisonError::into_inner).take()
        && matches!(child.try_wait(), Ok(None))
    {
        return child.kill().map_err(|e| e.to_string());
    }
    Ok(())
}

fn wait_for_exit(process_id: &str) {
    let Ok(id) = process_id.parse() else { return };
    // SAFETY: the handle is checked before use and closed once.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
        if !process.is_null() {
            WaitForSingleObject(process, INFINITE);
            CloseHandle(process);
        }
    }
}

fn restore_at_sign_in(wanted: bool) -> Result<(), String> {
    let key = CURRENT_USER.create(RUN_ONCE).map_err(|e| e.to_string())?;
    if wanted {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_string(RUN_ONCE_VALUE, format!("\"{}\" {RESTORE}", exe.display()))
            .map_err(|e| e.to_string())
    } else {
        // Already gone is what we want.
        let _ = key.remove_value(RUN_ONCE_VALUE);
        Ok(())
    }
}
