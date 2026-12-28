//! A Windows service with one job: replugging game controllers in software, which only an
//! administrator may do. The app starts it with the controllers to replug, and it stops by itself.
//!
//! Any program of the user can start it, so it accepts nothing but real game controllers
//! ([`windows_devices::is_real_controller`]).
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod service {
    use std::ffi::OsString;
    use std::time::Duration;

    use windows_devices::{Hold, SERVICE_NAME, replug};
    use windows_service::service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    };
    use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
    use windows_service::{define_windows_service, service_dispatcher};

    /// More than anyone plays with; it only keeps a nonsense request short.
    const MAX_CONTROLLERS: usize = 16;

    define_windows_service!(ffi_main, main);

    pub fn run() {
        // Fails when started by hand instead of by Windows, and then there is nothing to do.
        let _ = service_dispatcher::start(SERVICE_NAME, ffi_main);
    }

    fn main(arguments: Vec<OsString>) {
        let handler = |control| match control {
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        };
        let Ok(status) = service_control_handler::register(SERVICE_NAME, handler) else {
            return;
        };
        let report = |state| {
            let _ = status.set_service_status(ServiceStatus {
                service_type: ServiceType::OWN_PROCESS,
                current_state: state,
                controls_accepted: ServiceControlAccept::empty(),
                exit_code: ServiceExitCode::Win32(0),
                checkpoint: 0,
                wait_hint: Duration::default(),
                process_id: None,
            });
        };
        report(ServiceState::Running);
        // The first argument is the service's own name.
        let arguments: Vec<String> = arguments
            .into_iter()
            .skip(1)
            .filter_map(|a| a.into_string().ok())
            .collect();
        if let [hold, controllers @ ..] = &arguments[..]
            && let Some(hold) = Hold::from_argument(hold)
        {
            replug(&controllers[..controllers.len().min(MAX_CONTROLLERS)], hold);
        }
        report(ServiceState::Stopped);
    }
}

fn main() {
    #[cfg(windows)]
    service::run();
}
