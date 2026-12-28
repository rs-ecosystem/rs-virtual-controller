//! The page that shows everything a gamepad sends. Parts that this gamepad does not have are left out.

use facet::Facet;
use serde::{Deserialize, Serialize};

use super::names;
use crate::domain::calibration::{Measure, Outcome};
use crate::domain::connection::Connection;
use crate::domain::controls::{CONTROLS, Group};
use crate::domain::output::OutputKind;
use crate::engine::{ControllerSnapshot, Extra, Family, Status, TestSnapshot};
use crate::i18n::{Texts, fill};

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum MeasureChoice {
    Rest,
    Circle,
    Triggers,
    Gyro,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TestButton {
    pub label: String,
    pub down: bool,
}

/// A value from -1000 to 1000, and as text.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TestAxis {
    pub label: String,
    pub value: i32,
    pub text: String,
}

/// A stick, or a finger on a touchpad. Sticks run from -1000 to 1000 with down positive, and
/// fingers from 0 to 1000 from the top left.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct StickTest {
    pub spot: Spot,
    pub text: String,
    pub press: TestButton,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TouchpadTest {
    pub contacts: Vec<Spot>,
    pub text: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MotionTest {
    /// False until the player turns the sensors on.
    pub on: bool,
    /// Degrees.
    pub pitch: i32,
    pub roll: i32,
    pub yaw: i32,
    pub orientation: String,
    /// X, Y and Z; empty if the gamepad has no such sensor.
    pub gyroscope: Vec<TestAxis>,
    pub accelerometer: Vec<TestAxis>,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct BatteryTest {
    pub percent: u32,
    pub text: String,
    pub state: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // independent parts of the page
pub struct TestView {
    pub buttons: Vec<TestButton>,
    /// Buttons that no virtual controller has.
    pub extras: Vec<TestButton>,
    /// Up, down, left and right; empty if there is no D-pad.
    pub dpad: Vec<TestButton>,
    pub left: StickTest,
    pub right: StickTest,
    pub triggers: Vec<TestAxis>,
    pub touchpads: Vec<TouchpadTest>,
    pub motion: Option<MotionTest>,
    pub battery: Option<BatteryTest>,
    pub rate: String,
    pub can_vibrate: bool,
    /// What using the sensors or motors does to this gamepad, or empty.
    pub sensors_note: String,
    pub raw_buttons: Vec<TestButton>,
    pub raw_axes: Vec<TestAxis>,
    pub measuring: bool,
    pub calibration: String,
    pub calibration_failed: bool,
    pub can_reset_calibration: bool,
}

pub(super) fn view(t: &Texts, c: &ControllerSnapshot, x: &TestSnapshot) -> TestView {
    let style = names::own_style(c.facts.family).unwrap_or(OutputKind::Xbox);
    let has = |bit: u16| c.facts.buttons & bit != 0;
    let part = |wanted: fn(Group) -> bool, full: bool| -> Vec<TestButton> {
        CONTROLS
            .iter()
            .filter(|b| b.bit != 0 && wanted(b.group) && has(b.bit))
            .map(|b| TestButton {
                label: if full {
                    names::full(t, b, style)
                } else {
                    names::short(t, b, style).into()
                },
                down: x.state.buttons & b.bit != 0,
            })
            .collect()
    };
    let stick = |(sx, sy): (i16, i16), target: &str| StickTest {
        spot: Spot {
            x: thousandths(sx),
            y: thousandths(sy),
        },
        text: format!("X {}   Y {}", decimals(sx), decimals(sy)),
        press: TestButton {
            label: t.stick_press.into(),
            down: CONTROLS
                .iter()
                .any(|b| b.target == target && x.state.buttons & b.bit != 0),
        },
    };
    let trigger = |target: &str, v: i16| TestAxis {
        label: names::target(t, target, style),
        value: thousandths(v),
        text: decimals(v),
    };
    let quiet = c.facts.family == Family::PlayStation
        && c.connection == Connection::Bluetooth
        && c.status != Status::Converting;
    let (calibration, calibration_failed) = calibration(t, x);
    TestView {
        buttons: part(|g| matches!(g, Group::Buttons | Group::Shoulders), false),
        extras: c
            .facts
            .extras
            .iter()
            .zip(&x.extras)
            .map(|(extra, down)| TestButton {
                label: match extra {
                    Extra::Touchpad => t.touchpad_click.into(),
                    Extra::Paddle(n) => fill(t.paddle, &[&n.to_string()]),
                    Extra::Other(n) => fill(t.extra, &[&n.to_string()]),
                },
                down: *down,
            })
            .collect(),
        dpad: part(|g| g == Group::Dpad, true),
        left: stick(x.state.left, "leftstick"),
        right: stick(x.state.right, "rightstick"),
        triggers: vec![
            trigger("lefttrigger", x.state.left_trigger),
            trigger("righttrigger", x.state.right_trigger),
        ],
        touchpads: x.touches.iter().map(|f| touchpad(t, f)).collect(),
        motion: (c.facts.gyroscope || c.facts.accelerometer).then(|| motion(t, x)),
        battery: c.battery.map(|b| BatteryTest {
            percent: b.percent.into(),
            text: format!("{}%", b.percent),
            state: if b.charging {
                t.charging
            } else {
                t.discharging
            }
            .into(),
        }),
        rate: match x.rate {
            Some(r) if r >= 1.0 => {
                fill(t.rate, &[&format!("{r:.0}"), &format!("{:.1}", 1000.0 / r)])
            }
            _ => t.rate_wait.into(),
        },
        can_vibrate: c.facts.rumble,
        sensors_note: if quiet { t.sensors_note } else { "" }.into(),
        raw_buttons: raw_buttons(x),
        raw_axes: x
            .raw
            .axes
            .iter()
            .enumerate()
            .map(|(i, v)| TestAxis {
                label: fill(t.in_axis, &[&(i + 1).to_string()]),
                value: thousandths(*v),
                text: decimals(*v),
            })
            .collect(),
        measuring: x.measuring.is_some(),
        calibration,
        calibration_failed,
        can_reset_calibration: x.calibrated,
    }
}

fn touchpad(t: &Texts, fingers: &[(f32, f32)]) -> TouchpadTest {
    TouchpadTest {
        contacts: fingers
            .iter()
            .map(|(x, y)| Spot {
                x: whole(x * 1000.0),
                y: whole(y * 1000.0),
            })
            .collect(),
        text: if fingers.is_empty() {
            t.no_contact.into()
        } else {
            fill(t.contacts, &[&fingers.len().to_string()])
        },
    }
}

fn motion(t: &Texts, x: &TestSnapshot) -> MotionTest {
    // The graphs reach a quick turn, and a bit more than twice the pull of gravity.
    let axes = |values: Option<[f32; 3]>, unit: &str, most: f32| -> Vec<TestAxis> {
        values.map_or_else(Vec::new, |v| {
            ["X", "Y", "Z"]
                .into_iter()
                .zip(v)
                .map(|(label, v)| TestAxis {
                    label: label.into(),
                    value: whole((v / most * 1000.0).clamp(-1000.0, 1000.0)),
                    text: format!("{v:.2} {unit}"),
                })
                .collect()
        })
    };
    let [pitch, yaw, roll] = x.orientation.unwrap_or_default().map(whole);
    MotionTest {
        on: x.sensors_on,
        pitch,
        roll,
        yaw,
        orientation: x.orientation.map_or_else(String::new, |_| {
            let [p, r, y] = [pitch, roll, yaw].map(|v| v.to_string());
            fill(t.orientation, &[&p, &r, &y])
        }),
        gyroscope: axes(x.gyroscope, "rad/s", 8.0),
        accelerometer: axes(x.accelerometer, "m/s²", 20.0),
    }
}

/// Buttons by number, then the directions of each D-pad.
fn raw_buttons(x: &TestSnapshot) -> Vec<TestButton> {
    let buttons = x
        .raw
        .buttons
        .iter()
        .enumerate()
        .map(|(i, down)| TestButton {
            label: (i + 1).to_string(),
            down: *down,
        });
    let hats = x.raw.hats.iter().flat_map(|now| {
        [("↑", 1), ("→", 2), ("↓", 4), ("←", 8)].map(|(label, bit)| TestButton {
            label: label.into(),
            down: now & bit != 0,
        })
    });
    buttons.chain(hats).collect()
}

fn calibration(t: &Texts, x: &TestSnapshot) -> (String, bool) {
    if let Some(what) = x.measuring {
        let text = match what {
            Measure::Rest => t.m_rest,
            Measure::Circle => t.m_circle,
            Measure::Triggers => t.m_triggers,
            Measure::Gyro => t.m_gyro,
        };
        return (text.into(), false);
    }
    match x.outcome {
        Some((_, Outcome::HoldStill)) => (t.o_still.into(), true),
        Some((_, Outcome::PushFurther)) => (t.o_further.into(), true),
        Some((_, Outcome::Done)) => (t.o_done.into(), false),
        None if x.calibrated => (t.calibrated.into(), false),
        None => (String::new(), false),
    }
}

fn thousandths(v: i16) -> i32 {
    whole(f32::from(v) / 32767.0 * 1000.0)
}
fn decimals(v: i16) -> String {
    format!("{:.3}", (f32::from(v) / 32767.0).max(-1.0))
}
#[allow(clippy::cast_possible_truncation)] // small numbers, and saturating
fn whole(v: f32) -> i32 {
    v.round() as i32
}
