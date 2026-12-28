//! The text behind the copy-report button, in English so it can go straight into an issue. It leaves
//! out the serial number, because issues are public.

use std::fmt::Write;

use super::names;
use crate::domain::problem::Problem;
use crate::domain::settings::Language;
use crate::engine::Snapshot;
use crate::i18n::texts;

pub(super) fn text(s: &Snapshot) -> String {
    // Whatever language the player uses, whoever helps reads English.
    let or_ok = |p: &Option<Problem>| {
        p.as_ref().map_or_else(
            || "no problem reported".into(),
            |p| names::problem(texts(Language::English), p),
        )
    };
    let on = |b: bool| if b { "on" } else { "off" };
    let mut t = format!(
        "Rs Virtual Controller {} on {} {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let _ = writeln!(
        t,
        "Main switch: {}, hide original: {}",
        on(s.active),
        on(s.hide_original)
    );
    let _ = writeln!(t, "Virtual controller driver: {}", or_ok(&s.driver_problem));
    if s.windows {
        let _ = writeln!(
            t,
            "HidHide: {}{}, {}",
            if s.hidhide_installed {
                "found"
            } else {
                "not found"
            },
            if s.restart_needed {
                " (does not know this process)"
            } else {
                ""
            },
            or_ok(&s.hide_problem)
        );
        let _ = writeln!(
            t,
            "Replugging helper: {}",
            if s.helper_ready {
                "ready"
            } else {
                "not installed"
            }
        );
        let _ = writeln!(
            t,
            "Crash protection: {}",
            s.crash_guard_problem
                .as_deref()
                .unwrap_or("no problem reported")
        );
    } else {
        let _ = writeln!(t, "Hiding: {}", or_ok(&s.hide_problem));
    }
    if let Some(f) = &s.failure {
        let _ = writeln!(t, "Failure: {f}");
    }
    for c in &s.controllers {
        let _ = writeln!(
            t,
            "\n{} [{:04X}:{:04X}] {:?}, input {}, {:?}, output {:?}, layout {:?}, hidden {}\n  {} axes, {} buttons, {} hats\n  {:?}\n  Path: {}\n  Mapping: {}",
            c.name,
            c.vendor_id,
            c.product_id,
            c.status,
            if c.xinput { "X-Input" } else { "D-Input" },
            c.connection,
            c.output,
            c.layout,
            c.hidden,
            c.axes,
            c.buttons,
            c.hats,
            c.facts,
            c.path.as_deref().unwrap_or("-"),
            c.mapping,
        );
    }
    t
}
