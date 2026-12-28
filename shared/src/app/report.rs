//! The text behind the copy-report button, in English so it can go straight into an issue.

use std::fmt::Write;

use crate::engine::Snapshot;

pub(super) fn text(s: &Snapshot) -> String {
    let or_ok = |p: &Option<String>| p.clone().unwrap_or_else(|| "no problem reported".into());
    let on = |b: bool| if b { "on" } else { "off" };
    let mut t = format!(
        "Rs Controller {} on {} {}\n",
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
    let _ = writeln!(
        t,
        "HidHide: {}, {}",
        if s.hidhide_installed {
            "found"
        } else {
            "not found"
        },
        or_ok(&s.hide_problem)
    );
    let _ = writeln!(t, "Crash protection: {}", or_ok(&s.crash_guard_problem));
    if let Some(f) = &s.failure {
        let _ = writeln!(t, "Failure: {f}");
    }
    for c in &s.controllers {
        let _ = writeln!(
            t,
            "\n{} [{:04X}:{:04X}] {:?}, layout {:?}, hidden {}\n  {} axes, {} buttons, {} hats\n  Path: {}\n  Mapping: {}",
            c.name,
            c.vendor_id,
            c.product_id,
            c.status,
            c.layout,
            c.hidden,
            c.axes,
            c.buttons,
            c.hats,
            c.path.as_deref().unwrap_or("-"),
            c.mapping,
        );
    }
    t
}
