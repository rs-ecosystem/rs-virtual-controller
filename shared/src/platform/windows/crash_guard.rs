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
use super::{create_hider, helper};
use crate::engine::instance::SingleInstance;
use crate::engine::replug::{Hold, Replug};

const RUN_ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
const RUN_ONCE_VALUE: &str = "RsVirtualControllerRestore";
const GUARD: &str = "--guard";
const RESTORE: &str = "--restore";
const UNINSTALL: &str = "--uninstall";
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

/// Runs the clean-up, or changes the helper service, instead of the app if the arguments ask for it.
#[must_use]
pub fn run_maintenance(args: &[String], data_dir: &Path) -> bool {
    match args {
        [guard, id] if guard == GUARD => wait_for_exit(id),
        [restore] if restore == RESTORE => {}
        [uninstall] if uninstall == UNINSTALL => {
            // The uninstaller stops if a gamepad is still hidden: nothing could show it afterwards.
            let clean = restore(data_dir, Duration::from_secs(5)) && forget(data_dir);
            std::process::exit(i32::from(!clean));
        }
        [install] if install == helper::INSTALL => {
            helper::install();
            return true;
        }
        [remove] if remove == helper::REMOVE => {
            helper::remove();
            return true;
        }
        _ => return false,
    }
    if !restore(data_dir, Duration::from_secs(120)) {
        // Windows removes the entry before running it, so an unfinished clean-up has to ask again.
        let _ = restore_at_sign_in(true);
    }
    true
}

/// Shows what a dead copy left hidden. False if something still is.
fn restore(data_dir: &Path, patience: Duration) -> bool {
    let create = || {
        create_hider(
            data_dir,
            Box::new(|hiding| {
                let _ = restore_at_sign_in(hiding);
            }),
        )
    };
    let hidden = create().hidden();
    let restored = SingleInstance::new(INSTANCE_NAME).restore_after_crash(
        create,
        patience,
        Duration::from_secs(1),
    );
    // Programs only look for controllers when one arrives.
    if restored && !hidden.is_empty() {
        helper::Helper.replug(&hidden, Hold::Brief);
    }
    restored
}

/// Leaves no trace of this app in `HidHide`. Fine if that is not installed.
fn forget(data_dir: &Path) -> bool {
    let mut hider = create_hider(data_dir, Box::new(|_| {}));
    hider.forget_this_app() || hider.last_error().is_none()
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
