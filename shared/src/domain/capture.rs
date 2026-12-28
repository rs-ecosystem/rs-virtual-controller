//! Finds out which control the player pressed. The result is ready when the control is
//! released, so everything that moved during the press can be compared.

use std::collections::{BTreeMap, BTreeSet};

const PRESS: i32 = 20000;
const RELEASE: i32 = 10000;

/// Raw controller state, before any mapping.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawState {
    pub axes: Vec<i16>,
    pub buttons: Vec<bool>,
    pub hats: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Button,
    Trigger,
    /// Pushed in the direction that counts as positive.
    Stick,
}

#[derive(Debug)]
pub struct Capture {
    rest: RawState,
    buttons: BTreeSet<usize>,
    peaks: BTreeMap<usize, i32>,
    hat: Option<(usize, u8)>,
    pressed: bool,
}

impl Capture {
    #[must_use]
    pub fn new(rest: RawState) -> Self {
        Self {
            rest,
            buttons: BTreeSet::new(),
            peaks: BTreeMap::new(),
            hat: None,
            pressed: false,
        }
    }

    /// Returns true once, when a press has ended.
    pub fn update(&mut self, state: &RawState) -> bool {
        let mut active = false;
        for (i, (now, rest)) in state.buttons.iter().zip(&self.rest.buttons).enumerate() {
            if *now && !rest {
                self.buttons.insert(i);
                active = true;
            }
        }
        for (i, (now, rest)) in state.hats.iter().zip(&self.rest.hats).enumerate() {
            if now != rest {
                // Rolling a thumb over the d-pad passes through diagonals; keep only clean directions.
                if matches!(now, 1 | 2 | 4 | 8) {
                    self.hat.get_or_insert((i, *now));
                }
                active = true;
            }
        }
        for (i, (now, rest)) in state.axes.iter().zip(&self.rest.axes).enumerate() {
            let offset = i32::from(*now) - i32::from(*rest);
            let peak = self.peaks.get(&i).copied();
            if offset.abs() >= PRESS && offset.abs() > peak.unwrap_or(0).abs() {
                self.peaks.insert(i, offset);
            }
            active |= offset.abs()
                >= if self.peaks.contains_key(&i) {
                    RELEASE
                } else {
                    PRESS
                };
        }
        let ended = self.pressed && !active;
        self.pressed = active;
        ended
    }

    /// Forgets the last press so another can be captured.
    pub fn clear(&mut self) {
        self.buttons.clear();
        self.peaks.clear();
        self.hat = None;
        self.pressed = false;
    }

    /// False if several buttons were pressed together, so the results may not belong to one control.
    #[must_use]
    pub fn is_one_control(&self) -> bool {
        self.buttons.len() <= 1
    }

    /// Every way to read the pressed control as SDL bindings, best first.
    #[must_use]
    pub fn bindings(&self, kind: Kind) -> Vec<String> {
        let main = self
            .peaks
            .iter()
            .max_by_key(|(i, v)| (v.abs(), std::cmp::Reverse(**i)));
        if kind == Kind::Stick {
            return main
                .map(|(i, v)| format!("a{i}{}", if *v < 0 { "~" } else { "" }))
                .into_iter()
                .collect();
        }
        let mut found: Vec<String> = self
            .buttons
            .first()
            .map(|b| format!("b{b}"))
            .into_iter()
            .collect();
        found.extend(
            self.hat
                .map(|(hat, direction)| format!("h{hat}.{direction}")),
        );
        if let Some((&axis, &peak)) = main {
            // Many pads report L2/R2 as a button and an analog axis at once. The axis is the better trigger.
            let place = if kind == Kind::Trigger {
                0
            } else {
                found.len()
            };
            found.insert(place, self.pressed_axis(axis, peak));
        }
        found
    }

    /// An axis that acts like a trigger or button: full range if it rests at one end, else half range.
    fn pressed_axis(&self, axis: usize, peak: i32) -> String {
        let rests_at_end = self.rest.axes[axis].unsigned_abs() > 16000;
        match (rests_at_end, peak > 0) {
            (true, true) => format!("a{axis}"),
            (true, false) => format!("a{axis}~"),
            (false, true) => format!("+a{axis}"),
            (false, false) => format!("-a{axis}"),
        }
    }
}
