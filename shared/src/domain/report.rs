//! The controller state sent to games, in the layout of an Xbox controller.

use serde::{Deserialize, Serialize};

use super::settings::StickSettings;

/// Button bits exactly as `XInput` defines them (`XINPUT_GAMEPAD.wButtons`).
pub mod button {
    pub const UP: u16 = 0x0001;
    pub const DOWN: u16 = 0x0002;
    pub const LEFT: u16 = 0x0004;
    pub const RIGHT: u16 = 0x0008;
    pub const START: u16 = 0x0010;
    pub const BACK: u16 = 0x0020;
    pub const LEFT_STICK: u16 = 0x0040;
    pub const RIGHT_STICK: u16 = 0x0080;
    pub const LEFT_SHOULDER: u16 = 0x0100;
    pub const RIGHT_SHOULDER: u16 = 0x0200;
    pub const GUIDE: u16 = 0x0400;
    pub const A: u16 = 0x1000;
    pub const B: u16 = 0x2000;
    pub const X: u16 = 0x4000;
    pub const Y: u16 = 0x8000;
}

/// One complete controller state. Stick Y is positive when pushed up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PadReport {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub left_x: i16,
    pub left_y: i16,
    pub right_x: i16,
    pub right_y: i16,
}

/// SDL gamepad values: stick Y is positive when pushed *down*, triggers run 0..32767.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SdlState {
    pub buttons: u16,
    pub left: (i16, i16),
    pub right: (i16, i16),
    pub left_trigger: i16,
    pub right_trigger: i16,
}

impl PadReport {
    #[must_use]
    pub fn from_sdl(
        s: SdlState,
        deadzone: f64,
        left: &StickSettings,
        right: &StickSettings,
    ) -> Self {
        let (left_x, left_y) = shape(s.left.0, invert(s.left.1), deadzone, left);
        let (right_x, right_y) = shape(s.right.0, invert(s.right.1), deadzone, right);
        Self {
            buttons: cancel_opposites(s.buttons),
            left_trigger: trigger(s.left_trigger),
            right_trigger: trigger(s.right_trigger),
            left_x,
            left_y,
            right_x,
            right_y,
        }
    }
}

/// Plain negation would overflow for the lowest value.
pub(super) fn invert(v: i16) -> i16 {
    v.checked_neg().unwrap_or(i16::MAX)
}

fn trigger(v: i16) -> u8 {
    u8::try_from(v.max(0) >> 7).unwrap_or(u8::MAX)
}

/// A real d-pad cannot press up and down together, and some games misbehave if it does.
fn cancel_opposites(mut b: u16) -> u16 {
    for pair in [button::UP | button::DOWN, button::LEFT | button::RIGHT] {
        if b & pair == pair {
            b &= !pair;
        }
    }
    b
}

/// Radial deadzone, rescaled so movement starts from zero at its edge, followed by the
/// sensitivity curve. Both act on the distance from the centre, so the direction never changes.
fn shape(x: i16, y: i16, deadzone: f64, stick: &StickSettings) -> (i16, i16) {
    let x = if stick.invert_x { invert(x) } else { x };
    let y = if stick.invert_y { invert(y) } else { y };
    let sensitivity = if stick.sensitivity.is_finite() {
        stick.sensitivity.clamp(
            StickSettings::MIN_SENSITIVITY,
            StickSettings::MAX_SENSITIVITY,
        )
    } else {
        1.0
    };
    if deadzone <= 0.0 && (sensitivity - 1.0).abs() < f64::EPSILON {
        return (x, y);
    }
    let (dx, dy) = (f64::from(x) / 32767.0, f64::from(y) / 32767.0);
    let length = dx.hypot(dy);
    if length <= deadzone || length == 0.0 {
        return (0, 0);
    }
    // Past full deflection only the direction is kept, so diagonals of square-gate sticks survive.
    let scale = if length >= 1.0 {
        1.0
    } else {
        ((length - deadzone) / (1.0 - deadzone)).powf(1.0 / sensitivity) / length
    };
    (to_i16(dx * scale), to_i16(dy * scale))
}

#[allow(clippy::cast_possible_truncation)] // clamped to the range first
fn to_i16(v: f64) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(x: i16, y: i16, deadzone: f64, s: StickSettings) -> (i16, i16) {
        let r = PadReport::from_sdl(
            SdlState {
                left: (x, y),
                ..Default::default()
            },
            deadzone,
            &s,
            &StickSettings::default(),
        );
        (r.left_x, r.left_y)
    }
    fn plain() -> StickSettings {
        StickSettings::default()
    }

    #[test]
    fn stick_up_becomes_positive() {
        for (sdl, expected) in [(-32768, 32767), (32767, -32767), (0, 0)] {
            assert_eq!(left(0, sdl, 0.0, plain()).1, expected);
        }
    }

    #[test]
    fn triggers_cover_the_full_byte_range() {
        assert_eq!((trigger(32767), trigger(0), trigger(-5)), (255, 0, 0));
    }

    #[test]
    fn opposite_dpad_directions_cancel_out() {
        use button::{A, DOWN, LEFT, UP};
        assert_eq!(cancel_opposites(UP | DOWN | LEFT | A), LEFT | A);
    }

    #[test]
    fn deadzone_removes_drift_but_keeps_full_deflection() {
        assert_eq!(left(2000, 0, 0.1, plain()).0, 0);
        assert!((1..1000).contains(&left(3600, 0, 0.1, plain()).0));
        assert_eq!(left(32767, 0, 0.1, plain()).0, 32767);
        assert_eq!(left(32767, 32767, 0.1, plain()), (32767, -32767));
    }

    #[test]
    fn stick_can_be_inverted_per_direction() {
        let both = StickSettings {
            invert_x: true,
            invert_y: true,
            ..plain()
        };
        assert_eq!(left(i16::MIN, 1000, 0.0, both), (32767, 1000));
        let x = StickSettings {
            invert_x: true,
            ..plain()
        };
        assert_eq!(left(0, 1000, 0.0, x).1, -1000);
    }

    #[test]
    fn sensitivity_bends_the_middle_but_not_the_ends() {
        for (sensitivity, half) in [(0.5, 8192), (1.0, 16384), (2.0, 23170)] {
            let s = StickSettings {
                sensitivity,
                ..plain()
            };
            assert!((left(16384, 0, 0.0, s.clone()).0 - half).abs() <= 2);
            assert_eq!(left(0, 0, 0.0, s.clone()).0, 0);
            assert_eq!(left(32767, 0, 0.0, s).0, 32767);
        }
    }

    #[test]
    fn damaged_sensitivity_still_gives_a_working_stick() {
        for sensitivity in [0.0, -3.0, 1000.0, f64::NAN] {
            let x = left(
                16384,
                0,
                0.0,
                StickSettings {
                    sensitivity,
                    ..plain()
                },
            )
            .0;
            assert!((8000..24000).contains(&x));
        }
    }
}
