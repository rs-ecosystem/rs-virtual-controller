//! What a controller shows up as in games.

use serde::{Deserialize, Serialize};

use super::report::{PadReport, button, invert};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputKind {
    /// Xbox 360, read through `XInput`.
    #[default]
    Xbox,
    /// `DualShock` 4, read through D-Input and by games with PlayStation support.
    PlayStation,
}

/// A `DualShock` 4 state. Sticks run 0..255 with 128 in the middle and 0 at the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayStationReport {
    pub left: (u8, u8),
    pub right: (u8, u8),
    /// The d-pad as a compass direction in the low four bits, then one bit per button.
    pub buttons: u16,
    pub special: u8,
    pub left_trigger: u8,
    pub right_trigger: u8,
}

const NEUTRAL: u16 = 8;
const L2: u16 = 1 << 10;
const R2: u16 = 1 << 11;
const PS: u8 = 1;

/// By position: A is at the bottom like cross, B at the right like circle.
const BUTTONS: [(u16, u16); 10] = [
    (button::X, 1 << 4),
    (button::A, 1 << 5),
    (button::B, 1 << 6),
    (button::Y, 1 << 7),
    (button::LEFT_SHOULDER, 1 << 8),
    (button::RIGHT_SHOULDER, 1 << 9),
    (button::BACK, 1 << 12),
    (button::START, 1 << 13),
    (button::LEFT_STICK, 1 << 14),
    (button::RIGHT_STICK, 1 << 15),
];

impl From<&PadReport> for PlayStationReport {
    fn from(r: &PadReport) -> Self {
        let mut buttons = dpad(r.buttons);
        for (from, to) in BUTTONS {
            if r.buttons & from != 0 {
                buttons |= to;
            }
        }
        // Games read L2 and R2 as buttons as well as by how far they are pulled.
        if r.left_trigger > 0 {
            buttons |= L2;
        }
        if r.right_trigger > 0 {
            buttons |= R2;
        }
        Self {
            left: (axis(r.left_x), axis(invert(r.left_y))),
            right: (axis(r.right_x), axis(invert(r.right_y))),
            buttons,
            special: if r.buttons & button::GUIDE != 0 {
                PS
            } else {
                0
            },
            left_trigger: r.left_trigger,
            right_trigger: r.right_trigger,
        }
    }
}

fn axis(v: i16) -> u8 {
    u8::try_from((i32::from(v) + 32768) >> 8).unwrap_or(u8::MAX)
}

/// Clockwise from up, two steps per direction.
fn dpad(buttons: u16) -> u16 {
    let on = |b| buttons & b != 0;
    match (
        on(button::UP),
        on(button::RIGHT),
        on(button::DOWN),
        on(button::LEFT),
    ) {
        (true, false, _, false) => 0,
        (true, true, _, _) => 1,
        (false, true, false, _) => 2,
        (false, true, true, _) => 3,
        (false, false, true, false) => 4,
        (false, false, true, true) => 5,
        (false, false, false, true) => 6,
        (true, false, _, true) => 7,
        (false, false, false, false) => NEUTRAL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert(r: PadReport) -> PlayStationReport {
        (&r).into()
    }

    #[test]
    fn idle_controller_is_centred() {
        let r = convert(PadReport::default());
        assert_eq!((r.left, r.right), ((128, 128), (128, 128)));
        assert_eq!((r.buttons, r.special, r.left_trigger), (NEUTRAL, 0, 0));
    }

    #[test]
    fn sticks_cover_the_range_and_up_is_zero() {
        let r = convert(PadReport {
            left_x: i16::MAX,
            left_y: i16::MAX,
            right_x: i16::MIN,
            right_y: i16::MIN,
            ..Default::default()
        });
        assert_eq!((r.left, r.right), ((255, 0), (0, 255)));
    }

    #[test]
    fn buttons_keep_their_position() {
        let one = |b| {
            convert(PadReport {
                buttons: b,
                ..Default::default()
            })
        };
        for (from, to) in [
            (button::A, 0x0020),
            (button::B, 0x0040),
            (button::X, 0x0010),
            (button::Y, 0x0080),
            (button::LEFT_SHOULDER, 0x0100),
            (button::RIGHT_STICK, 0x8000),
            (button::BACK, 0x1000),
            (button::START, 0x2000),
        ] {
            assert_eq!(one(from).buttons, to | NEUTRAL);
        }
        assert_eq!(
            (one(button::GUIDE).special, one(button::GUIDE).buttons),
            (1, NEUTRAL)
        );
    }

    #[test]
    fn dpad_points_all_eight_ways() {
        use button::{DOWN, LEFT, RIGHT, UP};
        let ways = [
            UP,
            UP | RIGHT,
            RIGHT,
            RIGHT | DOWN,
            DOWN,
            DOWN | LEFT,
            LEFT,
            LEFT | UP,
            0,
        ];
        assert_eq!(ways.map(dpad), [0, 1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn triggers_also_press_their_button() {
        let r = convert(PadReport {
            left_trigger: 1,
            right_trigger: 255,
            ..Default::default()
        });
        assert_eq!(
            (r.left_trigger, r.right_trigger, r.buttons),
            (1, 255, L2 | R2 | NEUTRAL)
        );
    }
}
