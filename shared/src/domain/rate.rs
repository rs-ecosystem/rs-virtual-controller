//! How often a gamepad reports.

use std::collections::VecDeque;

const WINDOW: u64 = 1_000_000_000;
/// Without a report for this long the gamepad is idle, and an old number would mislead.
const IDLE: u64 = 400_000_000;
const ENOUGH: usize = 8;

/// Times in nanoseconds. Everything in one report has the same time.
#[derive(Clone, Debug, Default)]
pub struct Rate(VecDeque<u64>);

impl Rate {
    pub fn see(&mut self, time: u64) {
        if self.0.back().is_none_or(|last| time > *last) {
            self.0.push_back(time);
        }
        while self
            .0
            .front()
            .is_some_and(|t| time.saturating_sub(*t) > WINDOW)
        {
            self.0.pop_front();
        }
    }

    /// Reports per second, while they come in.
    #[must_use]
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // a rough number
    pub fn hertz(&self, now: u64) -> Option<f32> {
        let (first, last) = (*self.0.front()?, *self.0.back()?);
        if self.0.len() < ENOUGH || now.saturating_sub(last) > IDLE {
            return None;
        }
        Some(((self.0.len() - 1) as f64 / ((last - first) as f64 / 1e9)) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_reports_and_not_what_is_in_them() {
        let mut r = Rate::default();
        for i in 0..500 {
            let t = i * 4_000_000;
            r.see(t);
            r.see(t);
        }
        let last = 499 * 4_000_000;
        assert!((r.hertz(last).unwrap() - 250.0).abs() < 0.5);
        assert_eq!(r.hertz(last + 500_000_000), None);
        assert_eq!(Rate::default().hertz(0), None);
    }
}
