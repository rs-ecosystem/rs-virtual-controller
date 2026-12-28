//! Corrects a gamepad whose sticks do not rest in the middle or do not reach the edge. It belongs to
//! one gamepad rather than a model, because wear is what causes this.

use serde::{Deserialize, Serialize};

use super::report::SdlState;

/// Less than this is not a full push, so there is nothing to learn from it.
const FAR: i32 = 16000;
/// More than this is a stick somebody holds, not one that rests.
const NEAR: i32 = 9000;
/// A resting value may wander this much.
const STILL: i32 = 2500;
/// The edge is put a little inside what was reached, so it can always be reached again.
const MARGIN: f64 = 0.98;
/// Turning slower than this, in radians per second, is the sensor's own error.
const TURNING: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Measure {
    Rest,
    Circle,
    Triggers,
    Gyro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Done,
    /// Something moved that should not have.
    HoldStill,
    /// Nothing was pushed far enough.
    PushFurther,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Axis {
    centre: i16,
    /// How far it goes each way; 0 if that was not measured.
    low: i16,
    high: i16,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Calibration {
    /// Left X and Y, right X and Y.
    sticks: [Axis; 4],
    triggers: [Axis; 2],
    /// What the gyroscope says while nothing turns.
    gyro: [f32; 3],
}

impl Calibration {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    #[must_use]
    pub fn apply(&self, s: SdlState) -> SdlState {
        let [lx, ly, rx, ry] = &self.sticks;
        SdlState {
            buttons: s.buttons,
            left: (lx.correct(s.left.0), ly.correct(s.left.1)),
            right: (rx.correct(s.right.0), ry.correct(s.right.1)),
            left_trigger: self.triggers[0].correct(s.left_trigger).max(0),
            right_trigger: self.triggers[1].correct(s.right_trigger).max(0),
        }
    }

    #[must_use]
    pub fn turning(&self, gyro: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| gyro[i] - self.gyro[i])
    }

    /// Forgets the sticks and triggers, whose meaning changes with the mapping.
    pub fn forget_controls(&mut self) {
        (self.sticks, self.triggers) = Default::default();
    }
}

impl Axis {
    fn correct(&self, v: i16) -> i16 {
        if *self == Self::default() {
            return v;
        }
        let offset = f64::from(v) - f64::from(self.centre);
        let edge = match (offset < 0.0, self.low, self.high) {
            (true, 0, _) => f64::from(i16::MIN),
            (true, low, _) => f64::from(low),
            (false, _, 0) => f64::from(i16::MAX),
            (false, _, high) => f64::from(high),
        };
        let reach = (edge - f64::from(self.centre)).abs().max(1.0);
        #[allow(clippy::cast_possible_truncation)] // clamped to the range first
        let v = (offset / reach * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
        v
    }
}

/// Watches the gamepad for a moment, before any correction.
#[derive(Debug)]
pub struct Session {
    pub what: Measure,
    lows: [i32; 6],
    highs: [i32; 6],
    sums: [i64; 6],
    count: i64,
    turns: Vec<[f32; 3]>,
}

impl Session {
    #[must_use]
    pub fn new(what: Measure) -> Self {
        Self {
            what,
            lows: [i32::MAX; 6],
            highs: [i32::MIN; 6],
            sums: [0; 6],
            count: 0,
            turns: Vec::new(),
        }
    }

    pub fn see(&mut self, s: &SdlState) {
        let now = [
            s.left.0,
            s.left.1,
            s.right.0,
            s.right.1,
            s.left_trigger,
            s.right_trigger,
        ];
        for (i, v) in now.into_iter().map(i32::from).enumerate() {
            self.lows[i] = self.lows[i].min(v);
            self.highs[i] = self.highs[i].max(v);
            self.sums[i] += i64::from(v);
        }
        self.count += 1;
    }

    pub fn see_turning(&mut self, gyro: [f32; 3]) {
        self.turns.push(gyro);
    }

    /// Puts what was learned into the calibration, unless the outcome is a failure.
    pub fn finish(&self, c: &mut Calibration) -> Outcome {
        match self.what {
            Measure::Rest => self.rest(c),
            Measure::Circle => self.circle(c),
            Measure::Triggers => self.pull(c),
            Measure::Gyro => self.gyro(c),
        }
    }

    fn rest(&self, c: &mut Calibration) -> Outcome {
        if self.count == 0 {
            return Outcome::HoldStill;
        }
        let mean = |i: usize| i32::try_from(self.sums[i] / self.count).unwrap_or(0);
        let still = (0..4).all(|i| self.highs[i] - self.lows[i] <= STILL && mean(i).abs() <= NEAR);
        if !still {
            return Outcome::HoldStill;
        }
        for (i, axis) in c.sticks.iter_mut().enumerate() {
            axis.centre = to_i16(mean(i));
        }
        Outcome::Done
    }

    fn circle(&self, c: &mut Calibration) -> Outcome {
        let mut learned = false;
        for stick in [[0, 1], [2, 3]] {
            // Only a stick that went all the way round says something about its edge.
            if stick
                .iter()
                .all(|i| self.lows[*i] <= -FAR && self.highs[*i] >= FAR)
            {
                for i in stick {
                    c.sticks[i].low = inside(self.lows[i]);
                    c.sticks[i].high = inside(self.highs[i]);
                }
                learned = true;
            }
        }
        if learned {
            Outcome::Done
        } else {
            Outcome::PushFurther
        }
    }

    fn pull(&self, c: &mut Calibration) -> Outcome {
        let mut learned = false;
        for i in 0..2 {
            if self.highs[i + 4] >= FAR {
                c.triggers[i].high = inside(self.highs[i + 4]);
                learned = true;
            }
        }
        if learned {
            Outcome::Done
        } else {
            Outcome::PushFurther
        }
    }

    #[allow(clippy::cast_precision_loss)] // a few hundred samples
    fn gyro(&self, c: &mut Calibration) -> Outcome {
        let moved = self.turns.iter().flatten().any(|v| v.abs() > TURNING);
        if self.turns.is_empty() || moved {
            return Outcome::HoldStill;
        }
        let n = self.turns.len() as f32;
        c.gyro = std::array::from_fn(|i| self.turns.iter().map(|t| t[i]).sum::<f32>() / n);
        Outcome::Done
    }
}

#[allow(clippy::cast_possible_truncation)] // smaller than it was
fn inside(edge: i32) -> i16 {
    to_i16((f64::from(edge) * MARGIN) as i32)
}

fn to_i16(v: i32) -> i16 {
    i16::try_from(v).unwrap_or(if v < 0 { i16::MIN } else { i16::MAX })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(x: i16, y: i16) -> SdlState {
        SdlState {
            left: (x, y),
            ..Default::default()
        }
    }
    fn measure(c: &mut Calibration, what: Measure, seen: &[SdlState]) -> Outcome {
        let mut s = Session::new(what);
        seen.iter().for_each(|x| s.see(x));
        s.finish(c)
    }

    #[test]
    fn nothing_measured_changes_nothing() {
        let c = Calibration::default();
        for v in [i16::MIN, -5, 0, 77, i16::MAX] {
            assert_eq!(c.apply(left(v, v)).left, (v, v));
        }
    }

    #[test]
    fn a_worn_stick_rests_in_the_middle_and_reaches_the_edge() {
        let mut c = Calibration::default();
        let rest = [left(3000, -200), left(3100, -200), left(2900, -200)];
        assert_eq!(measure(&mut c, Measure::Rest, &rest), Outcome::Done);
        assert_eq!(c.apply(left(3000, -200)).left, (0, 0));
        let round = [
            left(-24000, 0),
            left(0, -25000),
            left(28000, 0),
            left(0, 26000),
        ];
        assert_eq!(measure(&mut c, Measure::Circle, &round), Outcome::Done);
        assert_eq!(c.apply(left(28000, 26000)).left, (32767, 32767));
        assert_eq!(c.apply(left(-24000, -25000)).left, (-32768, -32768));
        assert_eq!(c.apply(left(3000, -200)).left, (0, 0)); // the middle stays
        let half = c.apply(left(15000, 0)).left.0;
        assert!((15000..18000).contains(&half), "{half}");
        // The right stick was not moved, so nothing is claimed about it.
        assert_eq!(c.sticks[2], Axis::default());
    }

    #[test]
    fn a_failed_measurement_changes_nothing() {
        let mut c = Calibration::default();
        let moving = [left(0, 0), left(8000, 0)];
        assert_eq!(measure(&mut c, Measure::Rest, &moving), Outcome::HoldStill);
        let held = [left(30000, 0); 3];
        assert_eq!(measure(&mut c, Measure::Rest, &held), Outcome::HoldStill);
        assert_eq!(
            measure(&mut c, Measure::Circle, &held),
            Outcome::PushFurther
        );
        assert_eq!(
            measure(&mut c, Measure::Triggers, &held),
            Outcome::PushFurther
        );
        assert_eq!(measure(&mut c, Measure::Gyro, &held), Outcome::HoldStill);
        assert_eq!(measure(&mut c, Measure::Rest, &[]), Outcome::HoldStill);
        assert!(c.is_empty());
    }

    #[test]
    fn a_weak_trigger_reaches_the_end() {
        let mut c = Calibration::default();
        let pull = |v| SdlState {
            left_trigger: v,
            ..Default::default()
        };
        assert_eq!(
            measure(&mut c, Measure::Triggers, &[pull(0), pull(20000)]),
            Outcome::Done
        );
        assert_eq!(c.apply(pull(20000)).left_trigger, 32767);
        assert_eq!(c.apply(pull(0)).left_trigger, 0);
        c.forget_controls();
        assert!(c.is_empty());
    }

    #[test]
    fn a_drifting_gyroscope_is_corrected_only_if_it_lies_still() {
        let mut c = Calibration::default();
        let mut s = Session::new(Measure::Gyro);
        s.see_turning([0.02, -0.01, 0.0]);
        s.see_turning([0.04, -0.01, 0.0]);
        assert_eq!(s.finish(&mut c), Outcome::Done);
        assert!(c.turning([0.03, -0.01, 0.0]).iter().all(|v| v.abs() < 1e-6));
        s.see_turning([1.0, 0.0, 0.0]);
        assert_eq!(s.finish(&mut c), Outcome::HoldStill);
    }
}
