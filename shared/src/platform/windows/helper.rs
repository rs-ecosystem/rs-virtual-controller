//! The helper service that replugs controllers: installing it, and asking it to work.
//!
//! It lives in Program Files, where only administrators can write, because it runs with system rights.

use std::ffi::{OsStr, OsString, c_void};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_devices::{HELPER_VERSION, Hold, SERVICE_NAME};
use windows_service::service::{
    ServiceAccess, ServiceErrorControl, ServiceInfo, ServiceStartType, ServiceState, ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Services::SetServiceObjectSecurity;
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

use super::wide;
use crate::engine::replug::Replug;

pub const INSTALL: &str = "--install-helper";
pub const REMOVE: &str = "--remove-helper";

/// Built first and put in here; empty in builds that are only checked.
static PROGRAM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/helper.exe"));

const FOLDER: &str = "Rs Virtual Controller";
const FILE_PREFIX: &str = "RsVirtualControllerHelper-";
/// Service, folder and files of the helper before version 0.5.
const OLD: [&str; 3] = ["RsControllerHelper", "Rs Controller", "RsControllerHelper-"];
const ALREADY_RUNNING: i32 = 1056;
/// System and administrators as usual; signed-in users may look and start it (`RP`), nothing else.
const PERMISSIONS: &str =
    "D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPLORC;;;IU)";

pub struct Helper;

impl Replug for Helper {
    fn is_ready(&self) -> bool {
        open(
            SERVICE_NAME,
            ServiceAccess::QUERY_CONFIG | ServiceAccess::START,
        )
        .and_then(|service| service.query_config())
        .is_ok_and(|config| {
            config
                .executable_path
                .to_string_lossy()
                .contains(&file_name())
        })
    }

    fn replug(&self, ids: &[String], hold: Hold) {
        let arguments: Vec<OsString> = std::iter::once(hold.argument().into())
            .chain(ids.iter().map(Into::into))
            .collect();
        if !start(&arguments) {
            // It is still busy with another controller, for a few seconds at most.
            std::thread::spawn(move || {
                for _ in 0..40 {
                    std::thread::sleep(Duration::from_millis(250));
                    if start(&arguments) {
                        return;
                    }
                }
            });
        }
    }
}

/// Returns false if it should be tried again.
fn start(arguments: &[OsString]) -> bool {
    match open(SERVICE_NAME, ServiceAccess::START).and_then(|service| service.start(arguments)) {
        Err(windows_service::Error::Winapi(e)) => e.raw_os_error() != Some(ALREADY_RUNNING),
        _ => true,
    }
}

fn open(
    name: &str,
    access: ServiceAccess,
) -> windows_service::Result<windows_service::service::Service> {
    ServiceManager::local_computer(None::<&OsStr>, ServiceManagerAccess::CONNECT)?
        .open_service(name, access)
}

fn file_name() -> String {
    format!("{FILE_PREFIX}{HELPER_VERSION}.exe")
}

/// Asks Windows for permission and continues in a second copy of this program. If the player
/// declines, nothing changes.
pub fn request(install: bool) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = wide(&exe.to_string_lossy());
    let argument = wide(if install { INSTALL } else { REMOVE });
    // The question blocks until it is answered, and the controllers must keep working meanwhile.
    std::thread::spawn(move || {
        let verb = wide("runas");
        // SAFETY: every string is null-terminated and outlives the call.
        unsafe {
            ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                exe.as_ptr(),
                argument.as_ptr(),
                null(),
                SW_HIDE,
            );
        }
    });
}

/// Runs in the second copy, as administrator.
pub fn install() -> Option<()> {
    if PROGRAM.is_empty() {
        return None;
    }
    let folder = program_files()?.join(FOLDER);
    std::fs::create_dir_all(&folder).ok()?;
    let program = folder.join(file_name());
    std::fs::write(&program, PROGRAM).ok()?;

    let info = ServiceInfo {
        name: SERVICE_NAME.into(),
        display_name: "Rs Virtual Controller Helper".into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::OnDemand,
        error_control: ServiceErrorControl::Normal,
        executable_path: program,
        launch_arguments: Vec::new(),
        dependencies: Vec::new(),
        account_name: None, // the system account
        account_password: None,
    };
    let access = ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE;
    let manager = ServiceManager::local_computer(None::<&OsStr>, access).ok()?;
    let service = if let Ok(old) = manager.open_service(SERVICE_NAME, ServiceAccess::ALL_ACCESS) {
        old.change_config(&info).ok()?;
        old
    } else {
        manager
            .create_service(&info, ServiceAccess::ALL_ACCESS)
            .ok()?
    };
    let _ = service
        .set_description("Replugs game controllers for Rs Virtual Controller, only when it asks.");

    let permissions = wide(PERMISSIONS);
    let mut descriptor = null_mut();
    // SAFETY: the text is null-terminated; the descriptor is used while valid and freed once.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            permissions.as_ptr(),
            SDDL_REVISION_1,
            &raw mut descriptor,
            null_mut(),
        ) != 0
        {
            SetServiceObjectSecurity(service.raw_handle(), DACL_SECURITY_INFORMATION, descriptor);
            LocalFree(descriptor.cast::<c_void>());
        }
    }
    remove_named(OLD);
    Some(())
}

/// Runs in the second copy, as administrator.
pub fn remove() {
    remove_named([SERVICE_NAME, FOLDER, FILE_PREFIX]);
    remove_named(OLD);
}

fn remove_named([service, folder, file_prefix]: [&str; 3]) -> Option<()> {
    if let Ok(service) = open(service, ServiceAccess::DELETE | ServiceAccess::QUERY_STATUS) {
        // It may still be giving a controller back, and must finish that.
        for _ in 0..60 {
            match service.query_status() {
                Ok(status) if status.current_state != ServiceState::Stopped => {
                    std::thread::sleep(Duration::from_millis(250));
                }
                _ => break,
            }
        }
        service.delete().ok()?;
    }
    // Also those of earlier versions.
    let folder = program_files()?.join(folder);
    for file in std::fs::read_dir(&folder).ok()?.flatten() {
        if file.file_name().to_string_lossy().starts_with(file_prefix) {
            // The process ends a moment after the service has stopped.
            for _ in 0..20 {
                if std::fs::remove_file(file.path()).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
    std::fs::remove_dir(folder).ok() // only if empty
}

/// Asked from Windows rather than read from the environment, which the user can change.
fn program_files() -> Option<PathBuf> {
    let program_files = FOLDERID_ProgramFiles;
    let mut path = null_mut();
    // SAFETY: on success the path is null-terminated; it is copied and then freed once.
    let folder = unsafe {
        let result = SHGetKnownFolderPath(&raw const program_files, 0, null_mut(), &raw mut path);
        let folder = (result >= 0).then(|| {
            let length = (0..).take_while(|i| *path.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(path, length))
        });
        CoTaskMemFree(path.cast::<c_void>());
        folder
    };
    folder.map(PathBuf::from)
}
