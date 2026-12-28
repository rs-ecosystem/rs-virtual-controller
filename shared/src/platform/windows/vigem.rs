//! Virtual Xbox 360 and `DualShock` 4 controllers through `ViGEmBus`.

use std::time::Duration;

use vigem_rust::controller::ds4::{Ds4Buttons, Ds4Notification, Ds4Report, Ds4SpecialButton};
use vigem_rust::error::BusError;
use vigem_rust::target::{DualShock4, NotificationReceiver, Ready, Xbox360};
use vigem_rust::{Client, ClientError, TargetHandle, X360Button, X360Notification, X360Report};

use crate::domain::output::{OutputKind, PlayStationReport};
use crate::domain::problem::Problem;
use crate::domain::report::PadReport;
use crate::engine::pads::{Feedback, PadFactory, VirtualPad};

const READY_PATIENCE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct VigemPads(Option<Client>);

impl PadFactory for VigemPads {
    fn connect(&mut self) -> Result<(), Problem> {
        if self.0.is_none() {
            self.0 = Some(Client::connect().map_err(|e| match e {
                ClientError::Bus(BusError::BusNotFound { .. }) => Problem::NoVirtualPadDriver,
                ClientError::Bus(BusError::VersionMismatch { .. }) => Problem::OldVirtualPadDriver,
                ClientError::Bus(BusError::AccessDenied { .. }) => Problem::SilentVirtualPadDriver,
                e => Problem::VirtualPadFailed(e.to_string()),
            })?);
        }
        Ok(())
    }

    fn create(&mut self, kind: OutputKind) -> Result<Box<dyn VirtualPad>, Problem> {
        let client = self.0.as_ref().ok_or(Problem::SilentVirtualPadDriver)?;
        // Without a free player slot or a reader the driver never reports ready, but the pad exists.
        Ok(match kind {
            OutputKind::Xbox => {
                let pending = client.new_x360_target().plug().map_err(stopped)?;
                let pad = match pending.wait_for_ready_timeout(READY_PATIENCE) {
                    Ok(pad) => pad,
                    Err(ClientError::ReadyTimeout { .. }) => pending.assume_ready(),
                    Err(e) => return Err(stopped(e)),
                };
                let notifications = pad.register_notification().map_err(stopped)?;
                Box::new(XboxPad {
                    pad,
                    notifications,
                    // The player slot arrives with the first message.
                    last: Feedback::default(),
                })
            }
            OutputKind::PlayStation => {
                let pending = client.new_ds4_target().plug().map_err(stopped)?;
                let pad = match pending.wait_for_ready_timeout(READY_PATIENCE) {
                    Ok(pad) => pad,
                    Err(ClientError::ReadyTimeout { .. }) => pending.assume_ready(),
                    Err(e) => return Err(stopped(e)),
                };
                let notifications = pad.register_notification().map_err(stopped)?;
                Box::new(PlayStationPad {
                    pad,
                    notifications,
                    last: Feedback::default(),
                })
            }
        })
    }

    fn disconnect(&mut self) {
        self.0 = None;
    }
}

#[allow(clippy::needless_pass_by_value)] // used with map_err
fn stopped(e: ClientError) -> Problem {
    Problem::VirtualPadFailed(e.to_string())
}

struct XboxPad {
    pad: TargetHandle<Xbox360, Ready>,
    notifications: NotificationReceiver<X360Notification>,
    last: Feedback,
}

impl VirtualPad for XboxPad {
    fn submit(&mut self, r: &PadReport) -> Result<bool, Problem> {
        let report = X360Report {
            buttons: X360Button::from_bits_retain(r.buttons),
            left_trigger: r.left_trigger,
            right_trigger: r.right_trigger,
            thumb_lx: r.left_x,
            thumb_ly: r.left_y,
            thumb_rx: r.right_x,
            thumb_ry: r.right_y,
        };
        delivered(self.pad.update(&report))
    }

    fn feedback(&mut self) -> Feedback {
        while let Ok(n) = self.notifications.try_recv() {
            self.last = Feedback {
                large_motor: n.large_motor,
                small_motor: n.small_motor,
                slot: Some(n.led_number).filter(|led| *led < 4),
            };
        }
        self.last
    }
}

impl Drop for XboxPad {
    fn drop(&mut self) {
        // Fails if the driver was removed meanwhile, and then there is nothing left to undo.
        let _ = self.pad.unplug();
    }
}

/// A pad that is not ready yet gets the report again later.
fn delivered(result: Result<(), ClientError>) -> Result<bool, Problem> {
    match result {
        Ok(()) => Ok(true),
        Err(ClientError::Bus(BusError::TargetNotReady { .. })) => Ok(false),
        Err(e) => Err(stopped(e)),
    }
}

struct PlayStationPad {
    pad: TargetHandle<DualShock4, Ready>,
    notifications: NotificationReceiver<Ds4Notification>,
    last: Feedback,
}

impl VirtualPad for PlayStationPad {
    fn submit(&mut self, r: &PadReport) -> Result<bool, Problem> {
        let r = PlayStationReport::from(r);
        let report = Ds4Report {
            thumb_lx: r.left.0,
            thumb_ly: r.left.1,
            thumb_rx: r.right.0,
            thumb_ry: r.right.1,
            buttons: Ds4Buttons::from_bits_retain(r.buttons),
            special: Ds4SpecialButton::from_bits_retain(r.special),
            trigger_left: r.left_trigger,
            trigger_right: r.right_trigger,
        };
        delivered(self.pad.update(&report))
    }

    fn feedback(&mut self) -> Feedback {
        while let Ok(n) = self.notifications.try_recv() {
            self.last = Feedback {
                large_motor: n.large_motor,
                small_motor: n.small_motor,
                slot: None,
            };
        }
        self.last
    }
}

impl Drop for PlayStationPad {
    fn drop(&mut self) {
        // Fails if the driver was removed meanwhile, and then there is nothing left to undo.
        let _ = self.pad.unplug();
    }
}
