//! Drives the app with made-up engine states.

use crux_core::Core;

use super::*;
use crate::domain::button_changes::Change;
use crate::engine::{LayoutSource, Status};

struct Shell {
    core: Core<RsApp>,
    /// Requests the engine has not answered, oldest first.
    waiting: Vec<(EngineOp, crux_core::Request<EngineRequest>)>,
    copied: Option<String>,
}

impl Shell {
    fn new(s: Snapshot) -> Self {
        let mut shell = Self {
            core: Core::new(),
            waiting: Vec::new(),
            copied: None,
        };
        shell.send(Event::Tick);
        shell.answer(s);
        shell
    }
    fn send(&mut self, event: Event) {
        let effects = self.core.process_event(event);
        self.take(effects);
    }
    fn take(&mut self, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Render(_) => {}
                Effect::Engine(r) => self
                    .waiting
                    .push((bincode::deserialize(&r.operation.payload).unwrap(), r)),
                Effect::Clipboard(r) => self.copied = Some(r.operation.text.clone()),
            }
        }
    }
    /// Answers the oldest request and returns what it asked for.
    fn answer(&mut self, s: Snapshot) -> EngineOp {
        let (op, mut request) = self.waiting.remove(0);
        let effects = self
            .core
            .resolve(&mut request, EngineReply::encode(&s))
            .unwrap();
        self.take(effects);
        op
    }
    fn view(&self) -> ViewModel {
        self.core.view()
    }
}

fn pad() -> ControllerSnapshot {
    ControllerSnapshot {
        key: "k".into(),
        name: "GX300".into(),
        status: Status::Converting,
        layout: LayoutSource::Known,
        slot: Some(0),
        deadzone: 0.08,
        ..Default::default()
    }
}
fn with(controllers: Vec<ControllerSnapshot>) -> Snapshot {
    Snapshot {
        active: true,
        hide_original: true,
        converts: true,
        hidhide_installed: true,
        controllers,
        ..Default::default()
    }
}

#[test]
fn shows_the_converted_controller() {
    let v = Shell::new(with(vec![pad()])).view();
    assert_eq!(v.title, "1 kontroler jadi Xbox");
    let c = &v.controllers[0];
    assert_eq!(
        (c.mode, c.player.as_str(), c.convert, c.deadzone_percent),
        (CardMode::Live, "Pemain 1", true, 8)
    );
    assert!(v.notices.is_empty() && v.empty_title.is_empty() && c.guess_notice.is_empty());
}

#[test]
fn explains_missing_drivers() {
    let s = Snapshot {
        driver_problem: Some("belum terpasang".into()),
        hidhide_installed: false,
        ..with(vec![])
    };
    let v = Shell::new(s).view();
    assert_eq!(
        v.notices.iter().map(|n| n.action).collect::<Vec<_>>(),
        [NoticeAction::InstallVirtualPad]
    );
    let v = Shell::new(Snapshot {
        hidhide_installed: false,
        ..with(vec![pad()])
    })
    .view();
    assert_eq!(
        v.notices.iter().map(|n| n.action).collect::<Vec<_>>(),
        [NoticeAction::InstallHidHide]
    );
}

#[test]
fn off_says_so_and_reports_a_controller_that_is_still_hidden() {
    let paused = ControllerSnapshot {
        status: Status::Paused,
        ..pad()
    };
    let off = Snapshot {
        active: false,
        ..with(vec![paused])
    };
    let v = Shell::new(off.clone()).view();
    assert_eq!(
        (
            v.title.as_str(),
            v.controllers[0].mode,
            v.controllers[0].show_convert_switch
        ),
        ("Nonaktif", CardMode::Compact, false)
    );
    assert_eq!(v.tray_text, "Rs Controller: nonaktif");
    let v = Shell::new(Snapshot {
        hide_problem: Some("sibuk".into()),
        ..off
    })
    .view();
    assert!(v.notices[0].title.contains("masih tersembunyi") && v.subtitle.is_empty());
}

#[test]
fn a_switch_does_not_flicker_while_the_engine_works() {
    let mut shell = Shell::new(with(vec![]));
    shell.send(Event::Tick); // a read that started before the click
    shell.send(Event::SetActive(false));
    assert!(!shell.view().active);
    assert_eq!(shell.answer(with(vec![])), EngineOp::Poll); // still the old state
    assert!(!shell.view().active);
    assert_eq!(
        shell.answer(Snapshot {
            active: false,
            ..with(vec![])
        }),
        EngineOp::SetActive(false)
    );
    assert!(!shell.view().active);
}

#[test]
fn a_refused_change_shows_the_real_state() {
    let mut shell = Shell::new(with(vec![]));
    shell.send(Event::SetAutostart(true));
    assert!(shell.view().autostart);
    shell.answer(with(vec![]));
    assert!(!shell.view().autostart);
}

#[test]
fn reads_do_not_pile_up() {
    let mut shell = Shell::new(with(vec![]));
    for _ in 0..5 {
        shell.send(Event::Tick);
    }
    assert_eq!(shell.waiting.len(), 1);
}

#[test]
fn customize_opens_waits_and_closes() {
    let mut shell = Shell::new(with(vec![pad()]));
    shell.send(Event::OpenCustomize { key: "k".into() });
    assert_eq!(shell.view().controllers[0].mode, CardMode::Customize);
    shell.send(Event::PickButton {
        key: "k".into(),
        target: "a".into(),
    });
    let c = shell.view().controllers[0].customize.clone().unwrap();
    assert_eq!(
        (c.waiting_for.as_str(), c.prompt.as_str()),
        ("a", "Tekan tombol yang ingin dipakai untuk A")
    );
    let changed = ControllerSnapshot {
        changes: vec![Change {
            target: "a".into(),
            text: "A memakai B kamu".into(),
        }],
        change_message: Some("A dan B ditukar.".into()),
        ..pad()
    };
    assert_eq!(
        shell.answer(with(vec![changed])),
        EngineOp::Controller("k".into(), ControllerOp::StartChange("a".into()))
    );
    let c = shell.view().controllers[0].customize.clone().unwrap();
    assert!(
        c.can_reset
            && c.waiting_for.is_empty()
            && c.message == "A dan B ditukar."
            && c.changes.len() == 1
    );
    shell.send(Event::CloseCustomize { key: "k".into() });
    assert_eq!(shell.view().controllers[0].mode, CardMode::Live);
    assert_eq!(
        shell.waiting[0].0,
        EngineOp::Controller("k".into(), ControllerOp::CancelChange)
    );
}

#[test]
fn vibration_switch_shows_its_new_state_at_once() {
    let on = ControllerSnapshot {
        vibration: true,
        ..pad()
    };
    let mut shell = Shell::new(with(vec![on]));
    assert!(shell.view().controllers[0].vibration);
    shell.send(Event::SetVibration {
        key: "k".into(),
        on: false,
    });
    assert!(!shell.view().controllers[0].vibration);
    assert_eq!(
        shell.waiting[0].0,
        EngineOp::Controller("k".into(), ControllerOp::SetVibration(false))
    );
}

#[test]
fn stick_sliders_show_the_new_value_at_once() {
    let mut shell = Shell::new(with(vec![pad()]));
    shell.send(Event::OpenCustomize { key: "k".into() });
    shell.send(Event::SetSensitivity {
        key: "k".into(),
        stick: Stick::Right,
        percent: 150,
    });
    shell.send(Event::SetInvert {
        key: "k".into(),
        stick: Stick::Left,
        axis: StickAxis::Vertical,
        on: true,
    });
    let c = shell.view().controllers[0].customize.clone().unwrap();
    assert_eq!(
        (c.right.sensitivity_percent, c.left.sensitivity_percent),
        (150, 100)
    );
    assert!(c.left.invert_vertical && !c.left.invert_horizontal && c.can_reset);
}

#[test]
fn report_holds_what_is_needed_to_add_a_layout() {
    let c = ControllerSnapshot {
        vendor_id: 0x0079,
        product_id: 0x0006,
        mapping: "guid,GX300,a:b1,".into(),
        buttons: 15,
        ..pad()
    };
    let mut shell = Shell::new(with(vec![c]));
    shell.send(Event::CopyReport);
    let text = shell.copied.clone().unwrap();
    assert!(text.contains("[0079:0006]") && text.contains("15 buttons") && text.contains("a:b1"));
    assert_eq!(shell.view().copy_report_label, "Tersalin");
    shell.send(Event::CopiedShown);
    assert_eq!(shell.view().copy_report_label, "Salin laporan");
}
