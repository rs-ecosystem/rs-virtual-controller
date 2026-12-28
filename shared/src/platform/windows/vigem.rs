//! Virtual Xbox 360 controllers through `ViGEmBus`.

use std::time::Duration;

use vigem_rust::error::BusError;
use vigem_rust::target::{NotificationReceiver, Ready, Xbox360};
use vigem_rust::{Client, ClientError, TargetHandle, X360Button, X360Notification, X360Report};

use crate::domain::report::XboxReport;
use crate::engine::pads::{Feedback, PadFactory, VirtualPad};

const READY_PATIENCE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct VigemPads(Option<Client>);

impl PadFactory for VigemPads {
    fn connect(&mut self) -> Result<(), String> {
        if self.0.is_none() {
            self.0 = Some(Client::connect().map_err(|e| match e {
                ClientError::Bus(BusError::BusNotFound { .. }) => {
                    "Driver kontroler Xbox virtual (ViGEmBus) belum terpasang.".to_owned()
                }
                ClientError::Bus(BusError::VersionMismatch { .. }) => {
                    "Driver ViGEmBus terlalu lama. Pasang versi 1.22.".to_owned()
                }
                ClientError::Bus(BusError::AccessDenied { .. }) => {
                    "ViGEmBus terpasang tetapi tidak merespons. Restart PC.".to_owned()
                }
                e => format!("ViGEmBus tidak bisa dibuka: {e}"),
            })?);
        }
        Ok(())
    }

    fn create(&mut self) -> Result<Box<dyn VirtualPad>, String> {
        let client = self.0.as_ref().ok_or("ViGEmBus belum terhubung.")?;
        let pending = client.new_x360_target().plug().map_err(stopped)?;
        let pad = match pending.wait_for_ready_timeout(READY_PATIENCE) {
            Ok(pad) => pad,
            // With four other Xbox controllers there is no player slot, but the pad still exists.
            Err(ClientError::ReadyTimeout { .. }) => pending.assume_ready(),
            Err(e) => return Err(stopped(e)),
        };
        let notifications = pad.register_notification().map_err(stopped)?;
        Ok(Box::new(Pad {
            pad,
            notifications,
            // The player slot arrives with the first message.
            last: Feedback::default(),
        }))
    }

    fn disconnect(&mut self) {
        self.0 = None;
    }
}

#[allow(clippy::needless_pass_by_value)] // used with map_err
fn stopped(e: ClientError) -> String {
    format!("Kontroler virtual berhenti bekerja: {e}")
}

struct Pad {
    pad: TargetHandle<Xbox360, Ready>,
    notifications: NotificationReceiver<X360Notification>,
    last: Feedback,
}

impl VirtualPad for Pad {
    fn submit(&mut self, r: &XboxReport) -> Result<bool, String> {
        let report = X360Report {
            buttons: X360Button::from_bits_retain(r.buttons),
            left_trigger: r.left_trigger,
            right_trigger: r.right_trigger,
            thumb_lx: r.left_x,
            thumb_ly: r.left_y,
            thumb_rx: r.right_x,
            thumb_ry: r.right_y,
        };
        match self.pad.update(&report) {
            Ok(()) => Ok(true),
            Err(ClientError::Bus(BusError::TargetNotReady { .. })) => Ok(false),
            Err(e) => Err(stopped(e)),
        }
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

impl Drop for Pad {
    fn drop(&mut self) {
        // Fails if the driver was removed meanwhile, and then there is nothing left to undo.
        let _ = self.pad.unplug();
    }
}
