//! Watches for controllers and sends what they do, as customized, to a virtual controller.
//! All device work happens on one background thread; [`Engine`] is its safe front.

#[cfg(debug_assertions)]
pub mod demo;
pub mod hider;
pub mod identity;
pub mod instance;
pub mod multi_string;
pub mod pads;
pub mod replug;
mod sdl;
pub mod store;
mod worker;

use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::domain::calibration::{Measure, Outcome};
use crate::domain::capture::RawState;
use crate::domain::connection::Connection;
use crate::domain::mapping::{Bindings, Note};
use crate::domain::output::OutputKind;
use crate::domain::problem::Problem;
use crate::domain::report::{PadReport, SdlState};
use crate::domain::settings::{AppSettings, Language, StickSettings, Theme};
use crate::platform::{self, Driver};
use hider::DeviceHider;
use identity::Identify;
use pads::PadFactory;
use replug::Replug;
use store::SettingsStore;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    #[default]
    Preparing,
    /// Away for a moment, so that the virtual controller comes first.
    Replugging,
    Converting,
    WaitingForDriver,
    /// Connected, without a virtual controller. Games read it directly.
    Off,
    /// The main switch is off.
    Paused,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutSource {
    /// From the community database.
    Known,
    /// Recorded by the player.
    Custom,
    /// Guessed from the shape of the device; worth checking.
    #[default]
    Guessed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// Whose button names are printed on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Family {
    Xbox,
    PlayStation,
    #[default]
    Other,
}

/// A button that no virtual controller has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Extra {
    Touchpad,
    Paddle(u8),
    Other(u8),
}

/// What an open gamepad says about itself. Each model knows something else.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)] // that is what it says
pub struct Facts {
    /// Such as "PlayStation 4", or empty.
    pub model: String,
    pub family: Family,
    pub firmware: u16,
    pub rumble: bool,
    pub trigger_rumble: bool,
    pub light: bool,
    pub gyroscope: bool,
    pub accelerometer: bool,
    /// How many fingers each touchpad follows.
    pub touchpads: Vec<u8>,
    /// Its buttons, as bits of a report.
    pub buttons: u16,
    pub extras: Vec<Extra>,
}

/// A gamepad under test: what it sends, before the virtual controller's settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TestSnapshot {
    pub state: SdlState,
    /// In the order of [`Facts::extras`].
    pub extras: Vec<bool>,
    pub raw: RawState,
    /// The fingers on each touchpad, 0..1 from the top left.
    pub touches: Vec<Vec<(f32, f32)>>,
    pub sensors_on: bool,
    /// Radians per second, and metres per second squared.
    pub gyroscope: Option<[f32; 3]>,
    pub accelerometer: Option<[f32; 3]>,
    /// Pitch, yaw and roll in degrees.
    pub orientation: Option<[f32; 3]>,
    /// Reports per second.
    pub rate: Option<f32>,
    pub measuring: Option<Measure>,
    pub outcome: Option<(Measure, Outcome)>,
    pub calibrated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ControllerSnapshot {
    /// Stable across reconnects, and different for two controllers of the same model.
    pub key: String,
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub status: Status,
    /// The player wants a virtual controller for it.
    pub activated: bool,
    pub connection: Connection,
    pub serial: Option<String>,
    pub battery: Option<Battery>,
    /// Connected, but another program or Windows keeps it from being read.
    pub blocked: bool,
    /// An Xbox-style controller, as opposed to a D-Input one.
    pub xinput: bool,
    /// False if it could not be told from a virtual controller.
    pub convertible: bool,
    /// The original holds an earlier player number than the virtual controller.
    pub behind_original: bool,
    /// What games see it as.
    pub output: OutputKind,
    pub layout: LayoutSource,
    /// `XInput` slot 0..3.
    pub slot: Option<u8>,
    pub hidden: bool,
    pub deadzone: f64,
    pub vibration: bool,
    pub report: PadReport,
    /// The control that takes the next input pressed.
    pub waiting_for: Option<String>,
    pub note: Option<Note>,
    /// What every control uses, and what it would without the player's changes.
    pub bindings: Bindings,
    pub automatic: Bindings,
    pub facts: Facts,
    /// Present while its test is open.
    pub test: Option<TestSnapshot>,
    pub left_stick: StickSettings,
    pub right_stick: StickSettings,
    pub axes: usize,
    pub buttons: usize,
    pub hats: usize,
    pub path: Option<String>,
    pub mapping: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub active: bool,
    pub hide_original: bool,
    /// The player allowed replugging controllers in software.
    pub helper_ready: bool,
    /// Windows needs drivers and a helper that macOS does not.
    pub windows: bool,
    pub driver_problem: Option<Problem>,
    /// Why the original controller could not be hidden, or shown again.
    pub hide_problem: Option<Problem>,
    pub hidhide_installed: bool,
    /// `HidHide` does not let this process through, so nothing is hidden until the app is started again.
    pub restart_needed: bool,
    pub crash_guard_problem: Option<String>,
    pub autostart: bool,
    /// Installed, rather than started from anywhere.
    pub can_uninstall: bool,
    pub theme: Theme,
    pub language: Language,
    /// Set if the engine stopped; the app should show it rather than look idle.
    pub failure: Option<String>,
    pub controllers: Vec<ControllerSnapshot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum StickChange {
    InvertX(bool),
    InvertY(bool),
    Sensitivity(f64),
}

impl StickChange {
    pub fn apply(self, stick: &mut StickSettings) {
        match self {
            Self::InvertX(on) => stick.invert_x = on,
            Self::InvertY(on) => stick.invert_y = on,
            Self::Sensitivity(v) => {
                stick.sensitivity = v.clamp(
                    StickSettings::MIN_SENSITIVITY,
                    StickSettings::MAX_SENSITIVITY,
                );
            }
        }
    }
}

/// Something to do with one controller.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ControllerOp {
    /// Gives it a virtual controller, or takes that away again.
    Activate(bool),
    SetOutput(OutputKind),
    SetDeadzone(f64),
    SetVibration(bool),
    SetStick(Side, StickChange),
    /// The next control pressed becomes this Xbox button. Games receive nothing until then.
    StartChange(String),
    CancelChange,
    /// Makes a control use this input, or none if it is empty.
    SetBinding(String, String),
    ResetButton(String),
    /// Goes back to the automatic layout and plain sticks.
    ResetCustomizing,
    /// Opens or closes the test of this controller. One is open at a time.
    Test(bool),
    /// Motion sensors need more power, so they only run while they are looked at.
    SetSensors(bool),
    /// A short vibration: strong or light.
    Vibrate(bool),
    Measure(Measure),
    ResetCalibration,
    /// Straight ahead is where the gamepad points now.
    Recentre,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EngineOp {
    /// Only read the current state.
    Poll,
    /// The main switch. Off removes every virtual controller and gives the originals back to Windows.
    SetActive(bool),
    SetHideOriginal(bool),
    /// Installs or removes the helper service, which Windows asks permission for.
    SetHelper(bool),
    SetAutostart(bool),
    SetTheme(Theme),
    SetLanguage(Language),
    Install(Driver),
    /// Opens the uninstaller, which asks before it does anything and then closes the app.
    Uninstall,
    /// Stops waiting for a press, so one made later in a game does not change a layout, and testing.
    CancelChanges,
    Controller(String, ControllerOp),
}

type Command = (EngineOp, SyncSender<()>);

/// What the engine thread and its front share.
struct Shared(Mutex<Snapshot>);

pub struct Engine {
    commands: Sender<Command>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

/// The player's choice, else what was picked in the installer, else English.
fn language(settings: &AppSettings) -> Language {
    settings
        .language
        .or_else(platform::installed_language)
        .unwrap_or_default()
}

impl Engine {
    /// Starts with this computer's drivers.
    #[must_use]
    pub fn for_this_pc(data_dir: &Path) -> Self {
        Self::start(
            platform::pad_factory(),
            platform::hider(data_dir),
            platform::identifier(),
            platform::replugger(),
            SettingsStore::new(data_dir),
            Duration::from_secs(5),
        )
    }

    /// `reconnect_grace` is how long the virtual controller stays plugged in after a dropout.
    #[must_use]
    pub fn start(
        pads: Box<dyn PadFactory>,
        hider: Option<DeviceHider>,
        identifier: Box<dyn Identify>,
        replugger: Box<dyn Replug>,
        store: SettingsStore,
        reconnect_grace: Duration,
    ) -> Self {
        let (commands, inbox): (_, Receiver<Command>) = channel();
        let settings = store.load();
        let shared = Arc::new(Shared(Mutex::new(Snapshot {
            active: settings.active,
            hide_original: settings.hide_original,
            windows: platform::WINDOWS,
            autostart: platform::autostart(),
            can_uninstall: platform::can_uninstall(),
            theme: settings.theme,
            language: language(&settings),
            ..Snapshot::default()
        })));
        let output = shared.clone();
        let thread = std::thread::Builder::new()
            .name("controllers".into())
            .spawn(move || {
                worker::run(
                    pads,
                    hider,
                    identifier,
                    replugger,
                    store,
                    settings,
                    reconnect_grace,
                    &inbox,
                    &output.0,
                )
            })
            .ok();
        Self {
            commands,
            shared,
            thread,
        }
    }

    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        self.shared
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Carries out the operation and returns the state after it.
    pub fn execute(&self, op: EngineOp) -> Snapshot {
        match op {
            EngineOp::Poll => {}
            EngineOp::Install(driver) => platform::install(driver),
            EngineOp::Uninstall => platform::uninstall(),
            EngineOp::SetHelper(on) => platform::set_helper(on),
            EngineOp::SetAutostart(on) => {
                platform::set_autostart(on);
                self.shared
                    .0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .autostart = platform::autostart();
            }
            op => {
                let (done, finished) = sync_channel(1);
                if self.commands.send((op, done)).is_ok() {
                    // The engine answers within milliseconds; the limit only matters if a driver hangs.
                    let _ = finished.recv_timeout(Duration::from_secs(3));
                }
            }
        }
        self.snapshot()
    }

    /// Releases every controller and waits until originals are visible again.
    pub fn stop(&mut self) {
        // Closing the channel tells the thread to finish.
        self.commands = channel().0;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}
