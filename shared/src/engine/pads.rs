//! Virtual controllers, behind traits so the driver can be replaced or faked.

use crate::domain::output::OutputKind;
use crate::domain::problem::Problem;
use crate::domain::report::PadReport;

/// What games send back to the controller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Feedback {
    pub large_motor: u8,
    pub small_motor: u8,
    /// `XInput` player slot 0..3, or `None` until Windows assigns one. PlayStation pads have none.
    pub slot: Option<u8>,
}

/// One virtual controller that every program on the PC can see. Dropping it unplugs it.
pub trait VirtualPad {
    /// Returns false if the pad was not ready yet and the report must be sent again.
    ///
    /// # Errors
    /// With the reason if the driver stopped working.
    fn submit(&mut self, report: &PadReport) -> Result<bool, Problem>;
    fn feedback(&mut self) -> Feedback;
}

pub trait PadFactory: Send {
    /// # Errors
    /// With a reason for the player when the driver is missing or broken.
    fn connect(&mut self) -> Result<(), Problem>;
    /// # Errors
    /// With a reason for the player if the driver refuses.
    fn create(&mut self, kind: OutputKind) -> Result<Box<dyn VirtualPad>, Problem>;
    /// Drops the driver connection so the next `connect` starts fresh.
    fn disconnect(&mut self);
}

/// Accepts reports without sending them anywhere, so the app can be tried where the driver does not exist.
pub struct PreviewPads;

impl PadFactory for PreviewPads {
    fn connect(&mut self) -> Result<(), Problem> {
        Ok(())
    }
    fn create(&mut self, _: OutputKind) -> Result<Box<dyn VirtualPad>, Problem> {
        Ok(Box::new(PreviewPads))
    }
    fn disconnect(&mut self) {}
}

impl VirtualPad for PreviewPads {
    fn submit(&mut self, _: &PadReport) -> Result<bool, Problem> {
        Ok(true)
    }
    fn feedback(&mut self) -> Feedback {
        Feedback::default()
    }
}
