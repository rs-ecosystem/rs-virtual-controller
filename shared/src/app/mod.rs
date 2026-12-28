//! The Crux app: `Event` → `update` → `Model` → `view` → `ViewModel`.
//!
//! Controllers are handled by the engine thread ([`crate::engine`]); this app reads its state and
//! sends it operations through the opaque [`EngineRequest`] effect. The shell only renders the
//! [`ViewModel`] and sends events.

mod clipboard;
mod credits;
mod customize;
mod engine;
mod names;
mod report;
mod testing;
#[cfg(test)]
mod tests;
mod view;

use crux_core::macros::effect;
use crux_core::render::{RenderOperation, render};
use crux_core::{App, Command};
use facet::Facet;
use serde::{Deserialize, Serialize};

pub use clipboard::ClipboardRequest;
pub use credits::{Credit, CreditsView};
pub use customize::*;
pub use engine::{EngineReply, EngineRequest};
pub use testing::*;
pub use view::*;

use crate::domain::calibration::Measure;
use crate::domain::output::OutputKind;
use crate::domain::settings::{Language, Theme};
use crate::engine::{ControllerOp, ControllerSnapshot, EngineOp, Side, Snapshot, StickChange};
use crate::platform::Driver;

#[derive(Default)]
pub struct RsApp;

#[derive(Default)]
pub struct Model {
    tab: Tab,
    snapshot: Snapshot,
    /// False until the engine has answered once.
    ready: bool,
    /// The gamepad the player picked in the sidebar.
    selected: Option<String>,
    /// The controller whose Customize screen is open.
    customizing: Option<String>,
    /// The controller whose test is open.
    testing: Option<String>,
    copied: bool,
    polling: bool,
    /// The player's actions the engine has not answered yet. Until then the model already shows the
    /// expected result, and older state must not overwrite it.
    in_flight: u32,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub enum Tab {
    #[default]
    Controllers,
    Settings,
    /// Opened from the settings.
    Licences,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub enum LanguageChoice {
    #[default]
    English,
    Indonesian,
    Chinese,
    Japanese,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum OutputChoice {
    Xbox,
    PlayStation,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum Stick {
    Left,
    Right,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum StickAxis {
    Horizontal,
    Vertical,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum Event {
    /// Sent by a shell timer: often while the window is visible, now and then for the tray.
    Tick,
    WindowHidden,
    SelectTab(Tab),
    SetAppearance(Appearance),
    SetLanguage(LanguageChoice),
    SetActive(bool),
    SetHideOriginal(bool),
    /// Installs or removes the helper that replugs controllers. Windows asks for permission.
    SetHelper(bool),
    SetAutostart(bool),
    InstallVirtualPad,
    InstallHidHide,
    /// Opens the uninstaller, which asks first.
    Uninstall,
    CopyReport,
    /// The "copied" label has been shown long enough.
    CopiedShown,
    SelectGamepad {
        key: String,
    },
    /// Gives this gamepad a virtual controller, or takes that away again.
    Activate {
        key: String,
        on: bool,
    },
    SetDeadzone {
        key: String,
        percent: u32,
    },
    /// What games see the controller as.
    SetOutput {
        key: String,
        output: OutputChoice,
    },
    SetVibration {
        key: String,
        on: bool,
    },
    OpenCustomize {
        key: String,
    },
    CloseCustomize {
        key: String,
    },
    /// The next input pressed drives this control.
    PickButton {
        key: String,
        target: String,
    },
    CancelPick {
        key: String,
    },
    /// Makes a control use this input, or none if it is empty.
    SetBinding {
        key: String,
        target: String,
        binding: String,
    },
    ResetButton {
        key: String,
        target: String,
    },
    ResetCustomize {
        key: String,
    },
    SetSensitivity {
        key: String,
        stick: Stick,
        percent: u32,
    },
    SetInvert {
        key: String,
        stick: Stick,
        axis: StickAxis,
        on: bool,
    },
    OpenTest {
        key: String,
    },
    CloseTest {
        key: String,
    },
    SetSensors {
        key: String,
        on: bool,
    },
    Vibrate {
        key: String,
        strong: bool,
    },
    Measure {
        key: String,
        what: MeasureChoice,
    },
    ResetCalibration {
        key: String,
    },
    Recentre {
        key: String,
    },

    /// Internal, never sent by a shell. Must stay last so the generated variant numbers match.
    #[serde(skip)]
    #[facet(skip)]
    Engine {
        #[facet(opaque)]
        snapshot: Box<Option<Snapshot>>,
        polled: bool,
    },
}

#[effect(facet_typegen)]
#[derive(Debug)]
pub enum Effect {
    Render(RenderOperation),
    Engine(EngineRequest),
    Clipboard(ClipboardRequest),
}

impl App for RsApp {
    type Event = Event;
    type Model = Model;
    type ViewModel = ViewModel;
    type Effect = Effect;

    fn update(&self, event: Event, model: &mut Model) -> Command<Effect, Event> {
        match event {
            Event::Tick => {
                if model.polling {
                    return Command::done();
                }
                model.polling = true;
                engine::request(&EngineOp::Poll, true)
            }
            Event::Engine { snapshot, polled } => {
                if polled {
                    model.polling = false;
                } else {
                    model.in_flight = model.in_flight.saturating_sub(1);
                }
                match *snapshot {
                    Some(s) if model.in_flight == 0 && !(model.ready && s == model.snapshot) => {
                        model.snapshot = s;
                        model.ready = true;
                        render()
                    }
                    _ => Command::done(),
                }
            }
            Event::WindowHidden => {
                model.testing = None;
                act(model, EngineOp::CancelChanges, |_| {})
            }
            Event::SelectTab(tab) => {
                model.tab = tab;
                model.testing = None;
                // A press made on another screen must not change a layout.
                act(model, EngineOp::CancelChanges, |_| {})
            }
            Event::SetAppearance(a) => {
                let theme = match a {
                    Appearance::System => Theme::System,
                    Appearance::Light => Theme::Light,
                    Appearance::Dark => Theme::Dark,
                };
                act(model, EngineOp::SetTheme(theme), |s| s.theme = theme)
            }
            Event::SetLanguage(l) => {
                let language = match l {
                    LanguageChoice::English => Language::English,
                    LanguageChoice::Indonesian => Language::Indonesian,
                    LanguageChoice::Chinese => Language::Chinese,
                    LanguageChoice::Japanese => Language::Japanese,
                };
                act(model, EngineOp::SetLanguage(language), |s| {
                    s.language = language;
                })
            }
            Event::SetActive(on) => act(model, EngineOp::SetActive(on), |s| s.active = on),
            Event::SetHideOriginal(on) => act(model, EngineOp::SetHideOriginal(on), |s| {
                s.hide_original = on
            }),
            Event::SetHelper(on) => act(model, EngineOp::SetHelper(on), |_| {}),
            Event::SetAutostart(on) => act(model, EngineOp::SetAutostart(on), |s| s.autostart = on),
            Event::InstallVirtualPad => act(model, EngineOp::Install(Driver::VirtualPad), |_| {}),
            Event::Uninstall => act(model, EngineOp::Uninstall, |_| {}),
            Event::InstallHidHide => act(model, EngineOp::Install(Driver::HidHide), |_| {}),
            Event::CopyReport => {
                model.copied = true;
                let text = report::text(&model.snapshot);
                Command::request_from_shell(ClipboardRequest { text })
                    .then_send(|()| Event::Tick)
                    .and(render())
            }
            Event::CopiedShown => {
                model.copied = false;
                render()
            }
            Event::OpenCustomize { key } => {
                model.customizing = Some(key);
                render()
            }
            Event::CloseCustomize { key } => {
                model.customizing = None;
                control(model, key, ControllerOp::CancelChange, |_| {})
            }
            Event::SelectGamepad { key } => {
                model.tab = Tab::Controllers;
                model.selected = Some(key);
                (model.customizing, model.testing) = (None, None);
                // A press made while looking at another gamepad must not change a layout.
                act(model, EngineOp::CancelChanges, |_| {})
            }
            Event::Activate { key, on } => {
                // Asking for a virtual controller only makes sense with the main switch on.
                let turn_on = if on && !model.snapshot.active {
                    act(model, EngineOp::SetActive(true), |s| s.active = true)
                } else {
                    Command::done()
                };
                turn_on.and(control(model, key, ControllerOp::Activate(on), |c| {
                    c.activated = on;
                }))
            }
            Event::SetDeadzone { key, percent } => {
                let v = f64::from(percent) / 100.0;
                control(model, key, ControllerOp::SetDeadzone(v), |c| c.deadzone = v)
            }
            Event::SetOutput { key, output } => {
                let kind = match output {
                    OutputChoice::Xbox => OutputKind::Xbox,
                    OutputChoice::PlayStation => OutputKind::PlayStation,
                };
                control(model, key, ControllerOp::SetOutput(kind), |c| {
                    c.output = kind
                })
            }
            Event::SetVibration { key, on } => {
                control(model, key, ControllerOp::SetVibration(on), |c| {
                    c.vibration = on
                })
            }
            Event::PickButton { key, target } => {
                control(model, key, ControllerOp::StartChange(target.clone()), |c| {
                    (c.waiting_for, c.note) = (Some(target), None);
                })
            }
            Event::CancelPick { key } => control(model, key, ControllerOp::CancelChange, |c| {
                c.waiting_for = None
            }),
            Event::SetBinding {
                key,
                target,
                binding,
            } => control(
                model,
                key,
                ControllerOp::SetBinding(target, binding),
                |_| {},
            ),
            Event::ResetButton { key, target } => {
                control(model, key, ControllerOp::ResetButton(target), |_| {})
            }
            Event::ResetCustomize { key } => {
                control(model, key, ControllerOp::ResetCustomizing, |_| {})
            }
            Event::SetSensitivity {
                key,
                stick,
                percent,
            } => set_stick(
                model,
                key,
                stick,
                StickChange::Sensitivity(f64::from(percent) / 100.0),
            ),
            Event::SetInvert {
                key,
                stick,
                axis,
                on,
            } => set_stick(
                model,
                key,
                stick,
                match axis {
                    StickAxis::Horizontal => StickChange::InvertX(on),
                    StickAxis::Vertical => StickChange::InvertY(on),
                },
            ),
            Event::OpenTest { key } => {
                model.customizing = None;
                model.testing = Some(key.clone());
                control(model, key, ControllerOp::Test(true), |_| {})
            }
            Event::CloseTest { key } => {
                model.testing = None;
                control(model, key, ControllerOp::Test(false), |_| {})
            }
            Event::SetSensors { key, on } => {
                control(model, key, ControllerOp::SetSensors(on), |_| {})
            }
            Event::Vibrate { key, strong } => {
                control(model, key, ControllerOp::Vibrate(strong), |_| {})
            }
            Event::Measure { key, what } => {
                let what = match what {
                    MeasureChoice::Rest => Measure::Rest,
                    MeasureChoice::Circle => Measure::Circle,
                    MeasureChoice::Triggers => Measure::Triggers,
                    MeasureChoice::Gyro => Measure::Gyro,
                };
                control(model, key, ControllerOp::Measure(what), |_| {})
            }
            Event::ResetCalibration { key } => {
                control(model, key, ControllerOp::ResetCalibration, |_| {})
            }
            Event::Recentre { key } => control(model, key, ControllerOp::Recentre, |_| {}),
        }
    }

    fn view(&self, model: &Model) -> ViewModel {
        view::view(model)
    }
}

/// Sends the operation and shows its expected result right away.
fn act(
    model: &mut Model,
    op: EngineOp,
    expect: impl FnOnce(&mut Snapshot),
) -> Command<Effect, Event> {
    expect(&mut model.snapshot);
    model.in_flight += 1;
    engine::request(&op, false).and(render())
}

fn control(
    model: &mut Model,
    key: String,
    op: ControllerOp,
    expect: impl FnOnce(&mut ControllerSnapshot),
) -> Command<Effect, Event> {
    act(model, EngineOp::Controller(key.clone(), op), |s| {
        if let Some(c) = s.controllers.iter_mut().find(|c| c.key == key) {
            expect(c);
        }
    })
}

fn set_stick(
    model: &mut Model,
    key: String,
    stick: Stick,
    change: StickChange,
) -> Command<Effect, Event> {
    let side = match stick {
        Stick::Left => Side::Left,
        Stick::Right => Side::Right,
    };
    control(model, key, ControllerOp::SetStick(side, change), |c| {
        change.apply(match side {
            Side::Left => &mut c.left_stick,
            Side::Right => &mut c.right_stick,
        });
    })
}
