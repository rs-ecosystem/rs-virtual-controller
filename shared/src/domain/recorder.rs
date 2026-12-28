//! Records a layout by asking the player to press each control in turn.

use std::fmt::Write;

use super::capture::{Capture, Kind, RawState};
use super::fallback::safe_name;

#[derive(Debug)]
pub struct Step {
    /// SDL's name for the control.
    pub target: &'static str,
    /// Short name shown to the player.
    pub label: &'static str,
    pub prompt: &'static str,
    pub kind: Kind,
}

const fn step(target: &'static str, label: &'static str, prompt: &'static str, kind: Kind) -> Step {
    Step {
        target,
        label,
        prompt,
        kind,
    }
}

pub const STEPS: [Step; 21] = [
    step("a", "A", "Tekan tombol A (bawah)", Kind::Button),
    step("b", "B", "Tekan tombol B (kanan)", Kind::Button),
    step("x", "X", "Tekan tombol X (kiri)", Kind::Button),
    step("y", "Y", "Tekan tombol Y (atas)", Kind::Button),
    step("leftshoulder", "LB", "Tekan LB / L1", Kind::Button),
    step("rightshoulder", "RB", "Tekan RB / R1", Kind::Button),
    step(
        "lefttrigger",
        "LT",
        "Tarik LT / L2 sampai penuh, lalu lepas",
        Kind::Trigger,
    ),
    step(
        "righttrigger",
        "RT",
        "Tarik RT / R2 sampai penuh, lalu lepas",
        Kind::Trigger,
    ),
    step("back", "Back", "Tekan Back / Select", Kind::Button),
    step("start", "Start", "Tekan Start", Kind::Button),
    step(
        "guide",
        "Home",
        "Tekan tombol Home, atau lewati",
        Kind::Button,
    ),
    step(
        "leftstick",
        "Klik stik kiri",
        "Tekan stik kiri ke dalam (L3)",
        Kind::Button,
    ),
    step(
        "rightstick",
        "Klik stik kanan",
        "Tekan stik kanan ke dalam (R3)",
        Kind::Button,
    ),
    step("dpup", "D-pad atas", "Tekan D-pad atas", Kind::Button),
    step("dpdown", "D-pad bawah", "Tekan D-pad bawah", Kind::Button),
    step("dpleft", "D-pad kiri", "Tekan D-pad kiri", Kind::Button),
    step("dpright", "D-pad kanan", "Tekan D-pad kanan", Kind::Button),
    step(
        "leftx",
        "Stik kiri",
        "Dorong stik kiri ke kanan, lalu lepas",
        Kind::Stick,
    ),
    step(
        "lefty",
        "Stik kiri",
        "Dorong stik kiri ke bawah, lalu lepas",
        Kind::Stick,
    ),
    step(
        "rightx",
        "Stik kanan",
        "Dorong stik kanan ke kanan, lalu lepas",
        Kind::Stick,
    ),
    step(
        "righty",
        "Stik kanan",
        "Dorong stik kanan ke bawah, lalu lepas",
        Kind::Stick,
    ),
];

#[derive(Debug)]
pub struct Recorder {
    capture: Capture,
    bindings: Vec<(&'static str, String)>,
    index: usize,
    message: Option<String>,
}

impl Recorder {
    #[must_use]
    pub fn new(rest: RawState) -> Self {
        Self {
            capture: Capture::new(rest),
            bindings: Vec::new(),
            index: 0,
            message: None,
        }
    }

    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }
    #[must_use]
    pub fn step(&self) -> Option<&'static Step> {
        STEPS.get(self.index)
    }
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    pub fn skip(&mut self) {
        if self.step().is_some() {
            self.next();
        }
    }

    fn next(&mut self) {
        self.message = None;
        self.capture.clear();
        self.index += 1;
    }

    pub fn update(&mut self, state: &RawState) {
        let Some(step) = self.step() else { return };
        if !self.capture.update(state) {
            return;
        }
        let binding = self.capture.bindings(step.kind).into_iter().next();
        self.capture.clear();
        let Some(binding) = binding else {
            self.message = Some(
                if step.kind == Kind::Stick {
                    "Itu bukan gerakan stik. Coba lagi."
                } else {
                    "Tidak ada tombol yang terbaca. Coba lagi."
                }
                .into(),
            );
            return;
        };
        let same = |other: &str| other.trim_end_matches('~') == binding.trim_end_matches('~');
        if let Some((used, _)) = self.bindings.iter().find(|(_, b)| same(b)) {
            let earlier = STEPS
                .iter()
                .find(|s| s.target == *used)
                .map_or("", |s| s.prompt);
            self.message = Some(format!(
                "Tombol itu sudah dipakai untuk \"{earlier}\". Tekan yang lain, atau lewati."
            ));
            return;
        }
        self.bindings.push((step.target, binding));
        self.next();
    }

    #[must_use]
    pub fn mapping(&self, guid: &str, name: &str, platform: &str) -> String {
        let mut map = format!("{guid},{},", safe_name(name));
        for (target, binding) in &self.bindings {
            let _ = write!(map, "{target}:{binding},");
        }
        let _ = write!(map, "platform:{platform},");
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rest() -> RawState {
        RawState {
            axes: vec![0, 0, i16::MIN, 0],
            buttons: vec![false; 12],
            hats: vec![0],
        }
    }
    fn button(i: usize) -> RawState {
        let mut s = rest();
        s.buttons[i] = true;
        s
    }
    fn axis(i: usize, v: i16) -> RawState {
        let mut s = rest();
        s.axes[i] = v;
        s
    }
    fn press(r: &mut Recorder, s: &RawState) {
        r.update(s);
        r.update(&rest());
    }
    fn at(target: &str) -> Recorder {
        let mut r = Recorder::new(rest());
        while r.step().unwrap().target != target {
            r.skip();
        }
        r
    }
    fn bound(r: &Recorder) -> Vec<(&str, &str)> {
        r.bindings.iter().map(|(t, b)| (*t, b.as_str())).collect()
    }

    #[test]
    fn capture_happens_on_release() {
        let mut r = Recorder::new(rest());
        r.update(&button(3));
        assert_eq!(r.index(), 0);
        r.update(&rest());
        assert_eq!(bound(&r), [("a", "b3")]);
    }

    #[test]
    fn same_button_cannot_be_used_twice() {
        let mut r = Recorder::new(rest());
        press(&mut r, &button(3));
        press(&mut r, &button(3));
        assert_eq!(r.index(), 1);
        assert!(r.message().unwrap().contains("Tekan tombol A"));
    }

    #[test]
    fn trigger_prefers_analog_axis_over_its_button() {
        let mut r = at("lefttrigger");
        let mut s = axis(2, i16::MAX);
        s.buttons[6] = true;
        press(&mut r, &s);
        assert_eq!(bound(&r), [("lefttrigger", "a2")]);
    }

    #[test]
    fn shared_trigger_axis_is_split_into_halves() {
        let mut r = at("lefttrigger");
        press(&mut r, &axis(3, 32767));
        press(&mut r, &axis(3, -32768));
        assert_eq!(bound(&r), [("lefttrigger", "+a3"), ("righttrigger", "-a3")]);
    }

    #[test]
    fn reversed_stick_is_inverted() {
        let mut r = at("lefty");
        press(&mut r, &axis(1, -32768));
        assert_eq!(bound(&r), [("lefty", "a1~")]);
    }

    #[test]
    fn stick_step_rejects_buttons() {
        let mut r = at("leftx");
        press(&mut r, &button(1));
        assert!(r.is_empty() && r.message().is_some());
    }

    #[test]
    fn dpad_hat_is_recorded() {
        let mut r = at("dpdown");
        press(
            &mut r,
            &RawState {
                hats: vec![4],
                ..rest()
            },
        );
        assert_eq!(
            r.mapping("g", "Pad", "Windows"),
            "g,Pad,dpdown:h0.4,platform:Windows,"
        );
    }

    #[test]
    fn small_drift_is_ignored() {
        let mut r = Recorder::new(rest());
        press(&mut r, &axis(0, 6000));
        assert_eq!((r.index(), r.message()), (0, None));
    }
}
