//! Watches for controllers and mirrors each non-XInput one to a virtual Xbox controller.
//! All device work happens on one background thread; [`Engine`] is its safe front.

#[cfg(debug_assertions)]
pub mod demo;
pub mod hider;
pub mod instance;
pub mod multi_string;
pub mod pads;
mod sdl;
pub mod store;
mod worker;

use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::domain::button_changes::Change;
use crate::domain::report::XboxReport;
use crate::domain::settings::{StickSettings, Theme};
use crate::platform::{self, Driver};
use hider::DeviceHider;
use pads::PadFactory;
use store::SettingsStore;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    #[default]
    Preparing,
    Converting,
    AlreadyXInput,
    WaitingForDriver,
    /// Switched off for this controller only.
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WizardSnapshot {
    pub index: usize,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ControllerSnapshot {
    /// Stable across reconnects, and different for two controllers of the same model.
    pub key: String,
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub status: Status,
    pub layout: LayoutSource,
    /// `XInput` slot 0..3.
    pub slot: Option<u8>,
    pub hidden: bool,
    pub deadzone: f64,
    pub vibration: bool,
    pub report: XboxReport,
    pub wizard: Option<WizardSnapshot>,
    /// The Xbox button that takes the next control pressed.
    pub waiting_for: Option<String>,
    pub change_message: Option<String>,
    pub changes: Vec<Change>,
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
    /// False off Windows, where the app is a preview.
    pub converts: bool,
    pub driver_problem: Option<String>,
    /// Why the original controller could not be hidden, or shown again.
    pub hide_problem: Option<String>,
    pub hidhide_installed: bool,
    pub crash_guard_problem: Option<String>,
    pub autostart: bool,
    pub theme: Theme,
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
    SetEnabled(bool),
    SetDeadzone(f64),
    SetVibration(bool),
    SetStick(Side, StickChange),
    /// The next control pressed becomes this Xbox button. Games receive nothing until then.
    StartChange(String),
    CancelChange,
    ResetButton(String),
    /// Undoes every button change and stick setting, but keeps a recorded layout.
    ResetCustomizing,
    StartWizard,
    SkipWizardStep,
    CancelWizard,
    /// Forgets a recorded layout and goes back to the automatic one.
    ResetLayout,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EngineOp {
    /// Only read the current state.
    Poll,
    /// The main switch. Off removes every virtual controller and gives the originals back to Windows.
    SetActive(bool),
    SetHideOriginal(bool),
    SetAutostart(bool),
    SetTheme(Theme),
    Install(Driver),
    /// Stops waiting for a press, so one made later in a game does not change a layout.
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

impl Engine {
    /// Starts with this computer's drivers.
    #[must_use]
    pub fn for_this_pc(data_dir: &Path) -> Self {
        Self::start(
            platform::pad_factory(),
            platform::hider(data_dir),
            SettingsStore::new(data_dir),
            Duration::from_secs(30),
        )
    }

    /// `reconnect_grace` is how long the virtual controller stays plugged in after a dropout.
    #[must_use]
    pub fn start(
        pads: Box<dyn PadFactory>,
        hider: Option<DeviceHider>,
        store: SettingsStore,
        reconnect_grace: Duration,
    ) -> Self {
        let (commands, inbox): (_, Receiver<Command>) = channel();
        let settings = store.load();
        let shared = Arc::new(Shared(Mutex::new(Snapshot {
            active: settings.active,
            hide_original: settings.hide_original,
            converts: platform::CONVERTS,
            autostart: platform::autostart(),
            theme: settings.theme,
            ..Snapshot::default()
        })));
        let output = shared.clone();
        let thread = std::thread::Builder::new()
            .name("controllers".into())
            .spawn(move || {
                worker::run(
                    pads,
                    hider,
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
