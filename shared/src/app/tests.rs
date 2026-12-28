//! Drives the app with made-up engine states.

use crux_core::Core;

use super::*;
use crate::domain::calibration::Outcome;
use crate::domain::capture::RawState;
use crate::domain::connection::Connection;
use crate::domain::mapping::{Bindings, Note, assign_binding, effective};
use crate::domain::problem::Problem;
use crate::domain::report::PadReport;
use crate::domain::report::{SdlState, button};
use crate::engine::{Battery, Extra, Facts, Family, LayoutSource, Status, TestSnapshot};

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

const LAYOUT: &str =
    "guid,GX300,a:b1,b:b2,x:b0,y:b3,lefttrigger:a4,dpup:h0.1,leftx:a0,lefty:a1,platform:Windows,";

fn pad() -> ControllerSnapshot {
    ControllerSnapshot {
        bindings: effective(LAYOUT, &Bindings::new()),
        automatic: effective(LAYOUT, &Bindings::new()),
        facts: Facts {
            model: "PlayStation 4".into(),
            family: Family::PlayStation,
            buttons: button::A | button::UP | button::LEFT_STICK,
            ..Default::default()
        },
        key: "k".into(),
        name: "GX300".into(),
        status: Status::Converting,
        activated: true,
        convertible: true,
        connection: Connection::Bluetooth,
        serial: Some("A1-B2".into()),
        layout: LayoutSource::Known,
        slot: Some(0),
        axes: 6,
        buttons: 14,
        hats: 1,
        deadzone: 0.08,
        ..Default::default()
    }
}
fn idle() -> ControllerSnapshot {
    ControllerSnapshot {
        key: "idle".into(),
        status: Status::Off,
        activated: false,
        slot: None,
        ..pad()
    }
}
fn with(controllers: Vec<ControllerSnapshot>) -> Snapshot {
    Snapshot {
        active: true,
        hide_original: true,
        windows: true,
        hidhide_installed: true,
        helper_ready: true,
        controllers,
        ..Default::default()
    }
}
fn rows(c: &CustomizeView) -> impl Iterator<Item = MappingRow> + use<> {
    c.groups.clone().into_iter().flat_map(|g| g.rows)
}
fn shown(shell: &Shell) -> GamepadView {
    shell.view().gamepad.expect("a gamepad")
}
/// The colour, the words and the titles of the problems in the sidebar.
fn sidebar(s: Snapshot) -> (Tone, String, Vec<String>) {
    let row = Shell::new(s).view().gamepads[0].clone();
    (
        row.tone,
        row.status,
        row.trouble.into_iter().map(|t| t.title).collect(),
    )
}

#[test]
fn sidebar_tells_connected_from_virtual() {
    let v = Shell::new(with(vec![pad(), idle()])).view();
    let [first, second] = &v.gamepads[..] else {
        panic!()
    };
    assert_eq!(
        (first.tone, first.status.as_str()),
        (Tone::Info, "Virtual controller on")
    );
    assert_eq!(
        (second.tone, second.status.as_str()),
        (Tone::Success, "Connected")
    );
    assert_eq!(
        (first.connection.as_str(), first.serial.as_str()),
        ("Bluetooth", "SN A1-B2")
    );
    assert!(first.trouble.is_empty() && first.selected && !second.selected);
    assert_eq!(
        v.tray_text,
        "Rs Virtual Controller: virtual controllers on: 1"
    );
}

#[test]
fn problems_colour_the_row_and_explain_themselves() {
    let blocked = ControllerSnapshot {
        blocked: true,
        status: Status::Preparing,
        ..idle()
    };
    let (tone, status, why) = sidebar(with(vec![blocked]));
    assert_eq!(
        (tone, status.as_str(), why.len()),
        (Tone::Error, "Cannot be read", 1)
    );

    let waiting = ControllerSnapshot {
        status: Status::WaitingForDriver,
        ..pad()
    };
    let s = Snapshot {
        driver_problem: Some(Problem::NoVirtualPadDriver),
        ..with(vec![waiting])
    };
    let v = Shell::new(s.clone()).view();
    assert_eq!(
        v.gamepad.unwrap().notices[0].action,
        NoticeAction::InstallVirtualPad
    );
    assert_eq!(sidebar(s).0, Tone::Error);

    // Running, but not quite right: the colour warns and the words still say that it runs.
    let (tone, status, why) = sidebar(Snapshot {
        hidhide_installed: false,
        ..with(vec![pad()])
    });
    assert_eq!(
        (tone, status.as_str()),
        (Tone::Warning, "Virtual controller on")
    );
    assert_eq!(why, ["Presses may count twice"]);

    let second = ControllerSnapshot {
        behind_original: true,
        slot: Some(1),
        ..pad()
    };
    assert_eq!(sidebar(with(vec![second])).2, ["Seen as player 2"]);
    let unknown = ControllerSnapshot {
        convertible: false,
        ..idle()
    };
    assert_eq!(sidebar(with(vec![unknown])).0, Tone::Warning);
    let odd = ControllerSnapshot {
        axes: 0,
        buttons: 3,
        ..idle()
    };
    assert_eq!(sidebar(with(vec![odd])).2, ["Some input is missing"]);
}

#[test]
fn only_a_battery_that_is_running_out_is_a_problem() {
    let battery = |percent, charging| ControllerSnapshot {
        battery: Some(Battery { percent, charging }),
        ..idle()
    };
    assert_eq!(
        sidebar(with(vec![battery(12, false)])).2,
        ["Battery at 12%"]
    );
    assert_eq!(sidebar(with(vec![battery(12, true)])).0, Tone::Success);
    assert_eq!(sidebar(with(vec![battery(80, false)])).0, Tone::Success);
    let shell = Shell::new(with(vec![battery(80, false)]));
    assert_eq!(shown(&shell).about, "Bluetooth · Battery 80%");
}

#[test]
fn an_offer_is_not_a_problem() {
    let s = Snapshot {
        helper_ready: false,
        ..with(vec![pad()])
    };
    assert_eq!(sidebar(s.clone()).0, Tone::Info);
    let mut shell = Shell::new(s);
    assert_eq!(shown(&shell).notices[0].action, NoticeAction::InstallHelper);
    shell.send(Event::SetHelper(true));
    assert_eq!(shell.waiting[0].0, EngineOp::SetHelper(true));
    assert!(!shell.view().helper_ready); // not before Windows has agreed
}

#[test]
fn choosing_a_gamepad_shows_it_and_survives_its_absence() {
    let mut shell = Shell::new(with(vec![pad(), idle()]));
    assert_eq!(shown(&shell).key, "k");
    shell.send(Event::SelectTab(Tab::Settings));
    shell.send(Event::SelectGamepad { key: "idle".into() });
    assert!(shown(&shell).key == "idle" && shell.view().tab == Tab::Controllers);
    assert!(shell.view().gamepads[1].selected);
    shell.answer(with(vec![pad(), idle()]));
    shell.answer(with(vec![pad()])); // it went away
    assert_eq!(shown(&shell).key, "k");
    shell.send(Event::Tick);
    shell.answer(with(vec![pad(), idle()]));
    assert_eq!(shown(&shell).key, "idle");
}

#[test]
fn nothing_connected_invites_to_connect() {
    let v = Shell::new(with(vec![])).view();
    assert!(v.gamepads.is_empty() && v.gamepad.is_none() && v.empty_title == "Connect a gamepad");
}

#[test]
fn activating_switches_the_app_on_if_needed() {
    let off = ControllerSnapshot {
        status: Status::Paused,
        ..idle()
    };
    let mut shell = Shell::new(Snapshot {
        active: false,
        ..with(vec![off.clone()])
    });
    assert!(shown(&shell).activation.starts_with("Off") && shown(&shell).can_activate);
    shell.send(Event::Activate {
        key: "idle".into(),
        on: true,
    });
    let ops: Vec<_> = shell.waiting.iter().map(|(op, _)| op.clone()).collect();
    let activate = EngineOp::Controller("idle".into(), ControllerOp::Activate(true));
    assert_eq!(ops, [EngineOp::SetActive(true), activate]);
    assert!(shown(&shell).activated && shell.view().active);

    // Switched off as a whole, an activated gamepad says how to go on.
    let paused = ControllerSnapshot {
        activated: true,
        ..off
    };
    let shell = Shell::new(Snapshot {
        active: false,
        ..with(vec![paused])
    });
    assert_eq!(shown(&shell).notices[0].action, NoticeAction::TurnOn);
}

#[test]
fn a_switch_does_not_flicker_while_the_engine_works() {
    let mut shell = Shell::new(with(vec![idle()]));
    shell.send(Event::Tick); // a read that started before the click
    shell.send(Event::Activate {
        key: "idle".into(),
        on: true,
    });
    assert!(shown(&shell).activated);
    assert_eq!(shell.answer(with(vec![idle()])), EngineOp::Poll); // still the old state
    assert!(shown(&shell).activated);
    shell.answer(with(vec![ControllerSnapshot {
        activated: true,
        ..idle()
    }]));
    assert!(shown(&shell).activated);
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
    assert_eq!(shown(&shell).mode, DetailMode::Customize);
    shell.send(Event::PickButton {
        key: "k".into(),
        target: "a".into(),
    });
    let c = shown(&shell).customize.unwrap();
    assert_eq!(
        (c.waiting_for.as_str(), c.prompt.as_str()),
        ("a", "Press what to use for A")
    );
    let (changes, note) = assign_binding(LAYOUT, &Bindings::new(), "a", "b2").unwrap();
    let changed = ControllerSnapshot {
        bindings: effective(LAYOUT, &changes),
        note: Some(note),
        ..pad()
    };
    assert_eq!(
        shell.answer(with(vec![changed])),
        EngineOp::Controller("k".into(), ControllerOp::StartChange("a".into()))
    );
    let c = shown(&shell).customize.unwrap();
    assert!(c.can_reset && c.waiting_for.is_empty());
    assert_eq!(c.message, "A and B were swapped.");
    let changed: Vec<_> = rows(&c).filter(|r| r.changed).map(|r| r.target).collect();
    assert_eq!(changed, ["a", "b"]);
    shell.send(Event::CloseCustomize { key: "k".into() });
    assert_eq!(shown(&shell).mode, DetailMode::Live);
    assert_eq!(
        shell.waiting[0].0,
        EngineOp::Controller("k".into(), ControllerOp::CancelChange)
    );
}

#[test]
fn choosing_playstation_renames_the_buttons_at_once() {
    let mut shell = Shell::new(with(vec![pad()]));
    shell.send(Event::OpenCustomize { key: "k".into() });
    shell.send(Event::SetOutput {
        key: "k".into(),
        output: OutputChoice::PlayStation,
    });
    shell.send(Event::PickButton {
        key: "k".into(),
        target: "a".into(),
    });
    let c = shown(&shell);
    assert_eq!(c.output, OutputChoice::PlayStation);
    assert!(c.activation.contains("PlayStation"));
    assert_eq!(c.customize.unwrap().prompt, "Press what to use for Cross");
}

#[test]
fn switches_and_sliders_show_the_new_value_at_once() {
    let mut shell = Shell::new(with(vec![ControllerSnapshot {
        vibration: true,
        ..pad()
    }]));
    shell.send(Event::SetVibration {
        key: "k".into(),
        on: false,
    });
    assert!(!shown(&shell).vibration);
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
    let c = shown(&shell).customize.unwrap();
    assert_eq!(
        (c.right.sensitivity_percent, c.left.sensitivity_percent),
        (150, 100)
    );
    assert!(c.left.invert_vertical && !c.left.invert_horizontal && c.can_reset);
}

#[test]
fn report_holds_what_is_needed_to_add_a_layout_and_no_serial_number() {
    let c = ControllerSnapshot {
        vendor_id: 0x0079,
        product_id: 0x0006,
        mapping: LAYOUT.into(),
        ..pad()
    };
    let mut shell = Shell::new(with(vec![c]));
    shell.send(Event::CopyReport);
    let text = shell.copied.clone().unwrap();
    assert!(text.contains("[0079:0006]") && text.contains("14 buttons") && text.contains("a:b1"));
    assert!(text.contains("Bluetooth") && !text.contains("A1-B2"));
    assert_eq!(shell.view().copy_report_label, "Copied");
    shell.send(Event::CopiedShown);
    assert_eq!(shell.view().copy_report_label, "Copy report");
}

#[test]
fn the_app_starts_again_once_hidhide_does_not_know_it() {
    let s = Snapshot {
        restart_needed: true,
        helper_ready: false,
        ..with(vec![pad()])
    };
    let v = Shell::new(s.clone()).view();
    assert!(v.restart && v.notices[0].action == NoticeAction::Restart);
    // Allowing the helper now would not help yet.
    assert!(v.gamepad.unwrap().notices.is_empty());
    assert!(!Shell::new(with(vec![pad()])).view().restart);

    // Not while the player is in the middle of something.
    let busy = ControllerSnapshot {
        waiting_for: Some("a".into()),
        ..pad()
    };
    let v = Shell::new(Snapshot {
        controllers: vec![busy],
        ..s
    })
    .view();
    assert!(!v.restart && !v.notices.is_empty());
}

#[test]
fn every_control_shows_the_input_that_drives_it() {
    let pressed = ControllerSnapshot {
        report: PadReport {
            buttons: button::A,
            left_y: 32767,
            ..Default::default()
        },
        ..pad()
    };
    let mut shell = Shell::new(with(vec![pressed]));
    shell.send(Event::OpenCustomize { key: "k".into() });
    let c = shown(&shell).customize.unwrap();
    assert_eq!(rows(&c).count(), 25);
    let input = |target: &str| {
        let row = rows(&c).find(|r| r.target == target).unwrap();
        (row.input, row.has_input)
    };
    // By number, with the name that is printed on this gamepad.
    assert_eq!(input("a"), ("Button 2 · Cross".into(), true));
    assert_eq!(input("lefttrigger"), ("Axis 5 · L2".into(), true));
    assert_eq!(input("dpup"), ("D-pad 1 Up".into(), true));
    assert_eq!(input("-leftx"), ("Axis 1 − · Left stick Left".into(), true));
    assert_eq!(input("guide"), ("Not set".into(), false));
    let active: Vec<_> = rows(&c).filter(|r| r.active).map(|r| r.full_name).collect();
    assert_eq!(active, ["A", "Left stick Up"]);
    // 14 buttons, 4 directions, and 6 axes in three ways.
    assert_eq!(c.inputs.len(), 14 + 4 + 18);
    assert!(c.inputs.iter().all(|i| !i.label.is_empty()) && !c.can_reset);

    shell.send(Event::SetBinding {
        key: "k".into(),
        target: "guide".into(),
        binding: "b12".into(),
    });
    let op = ControllerOp::SetBinding("guide".into(), "b12".into());
    assert_eq!(shell.waiting[0].0, EngineOp::Controller("k".into(), op));
}

#[test]
fn names_on_the_gamepad_are_only_told_when_they_are_certain() {
    for (family, layout) in [
        (Family::Other, LayoutSource::Known),
        (Family::PlayStation, LayoutSource::Guessed),
    ] {
        let mut c = ControllerSnapshot { layout, ..pad() };
        c.facts.family = family;
        let mut shell = Shell::new(with(vec![c]));
        shell.send(Event::OpenCustomize { key: "k".into() });
        let c = shown(&shell).customize.unwrap();
        assert_eq!(rows(&c).next().unwrap().input, "Button 2");
    }
}

#[test]
fn details_list_only_what_the_gamepad_tells() {
    let labels = |c: ControllerSnapshot| -> Vec<String> {
        let shell = Shell::new(with(vec![c]));
        let details = shown(&shell).details;
        assert!(details.iter().all(|d| !d.value.is_empty()));
        details.into_iter().map(|d| d.label).collect()
    };
    let plain = labels(ControllerSnapshot {
        serial: None,
        facts: Facts::default(),
        ..pad()
    });
    let few = [
        "Connection",
        "Read through",
        "Inputs",
        "Button layout",
        "Original gamepad",
    ];
    assert_eq!(plain, few);
    let rich = labels(ControllerSnapshot {
        battery: Some(Battery {
            percent: 65,
            charging: true,
        }),
        vendor_id: 0x054C,
        facts: Facts {
            firmware: 0x100,
            rumble: true,
            light: true,
            gyroscope: true,
            touchpads: vec![2],
            ..pad().facts
        },
        ..pad()
    });
    assert_eq!(rich.len(), 15);
}

fn testing() -> TestSnapshot {
    TestSnapshot {
        state: SdlState {
            buttons: button::A,
            left: (-32768, 16384),
            left_trigger: 32767,
            ..Default::default()
        },
        extras: vec![true],
        raw: RawState {
            axes: vec![-32768],
            buttons: vec![false, true],
            hats: vec![1],
        },
        touches: vec![vec![(0.25, 1.0)]],
        ..Default::default()
    }
}

#[test]
fn the_test_shows_what_this_gamepad_has() {
    let mut c = ControllerSnapshot {
        test: Some(testing()),
        ..pad()
    };
    c.facts.extras = vec![Extra::Touchpad];
    let mut shell = Shell::new(with(vec![c.clone()]));
    assert!(shown(&shell).test.is_none());
    shell.send(Event::OpenTest { key: "k".into() });
    let op = EngineOp::Controller("k".into(), ControllerOp::Test(true));
    assert_eq!(shell.waiting[0].0, op);
    let v = shown(&shell);
    let t = v.test.unwrap();
    assert_eq!(v.mode, DetailMode::Test);
    // In the words that are printed on it, whatever games see.
    let names = |b: &[TestButton]| -> Vec<(String, bool)> {
        b.iter().map(|b| (b.label.clone(), b.down)).collect()
    };
    assert_eq!(names(&t.buttons), [("Cross".into(), true)]);
    assert_eq!(names(&t.extras), [("Touchpad click".into(), true)]);
    assert_eq!(names(&t.dpad), [("D-pad Up".into(), false)]);
    assert_eq!((t.left.spot.x, t.left.spot.y), (-1000, 500));
    assert_eq!(
        (t.triggers[0].value, t.triggers[0].text.as_str()),
        (1000, "1.000")
    );
    assert_eq!(t.touchpads[0].contacts, [Spot { x: 250, y: 1000 }]);
    assert!(t.motion.is_none() && t.battery.is_none() && t.sensors_note.is_empty());
    assert_eq!(
        names(&t.raw_buttons)[1..3],
        [("2".into(), true), ("↑".into(), true)]
    );

    // Read directly by games, this gamepad must be asked first.
    c.facts.gyroscope = true;
    c.status = Status::Off;
    shell.answer(with(vec![c]));
    let t = shown(&shell).test.unwrap();
    assert!(!t.motion.unwrap().on && !t.sensors_note.is_empty());

    shell.send(Event::SelectTab(Tab::Settings));
    shell.send(Event::SelectTab(Tab::Controllers));
    assert_eq!(shown(&shell).mode, DetailMode::Live);
}

#[test]
fn a_measurement_says_what_to_do_and_how_it_went() {
    let mut shell = Shell::new(with(vec![pad()]));
    shell.send(Event::OpenTest { key: "k".into() });
    shell.send(Event::Measure {
        key: "k".into(),
        what: MeasureChoice::Circle,
    });
    let mut say = |measuring, outcome| {
        let test = TestSnapshot {
            measuring,
            outcome,
            ..testing()
        };
        let c = ControllerSnapshot {
            test: Some(test),
            ..pad()
        };
        shell.send(Event::Tick);
        while !shell.waiting.is_empty() {
            shell.answer(with(vec![c.clone()]));
        }
        let t = shown(&shell).test.unwrap();
        (t.measuring, t.calibration, t.calibration_failed)
    };
    let (busy, text, _) = say(Some(Measure::Circle), None);
    assert!(busy && text.starts_with("Roll"));
    let (busy, text, failed) = say(None, Some((Measure::Circle, Outcome::PushFurther)));
    assert!(!busy && failed && !text.is_empty());
    assert!(!say(None, Some((Measure::Circle, Outcome::Done))).2);
}

#[test]
fn the_language_changes_everything_at_once() {
    let notes = Note::Swapped {
        target: "a".into(),
        with: "-lefty".into(),
    };
    let mut shell = Shell::new(with(vec![ControllerSnapshot {
        note: Some(notes),
        ..pad()
    }]));
    assert_eq!(shell.view().labels.settings, "Settings"); // English unless chosen otherwise
    shell.send(Event::OpenCustomize { key: "k".into() });
    for (language, settings, status, message) in [
        (
            LanguageChoice::Indonesian,
            "Pengaturan",
            "Virtual controller aktif",
            "A dan Stik kiri Atas ditukar.",
        ),
        (
            LanguageChoice::Chinese,
            "设置",
            "虚拟手柄已启用",
            "A 和 左摇杆 上 已互换。",
        ),
        (
            LanguageChoice::Japanese,
            "設定",
            "仮想コントローラー有効",
            "A と 左スティック 上 を入れ替えました。",
        ),
    ] {
        shell.send(Event::SetLanguage(language));
        let v = shell.view();
        assert_eq!(
            (v.language, v.labels.settings.as_str()),
            (language, settings)
        );
        assert_eq!(v.gamepads[0].status, status);
        assert_eq!(v.gamepad.unwrap().customize.unwrap().message, message);
    }
    // A report stays English, for whoever helps.
    shell.send(Event::CopyReport);
    assert!(shell.copied.unwrap().contains("no problem reported"));
}

#[test]
fn an_installed_app_can_be_uninstalled_from_its_settings() {
    assert!(!Shell::new(with(vec![])).view().can_uninstall);
    let mut shell = Shell::new(Snapshot {
        can_uninstall: true,
        ..with(vec![])
    });
    assert!(shell.view().can_uninstall);
    shell.send(Event::Uninstall);
    assert_eq!(shell.waiting[0].0, EngineOp::Uninstall);
}

#[test]
fn a_mac_is_not_told_about_windows() {
    let on_a_mac = |c: ControllerSnapshot, problem| Snapshot {
        windows: false,
        helper_ready: false,
        driver_problem: problem,
        ..with(vec![c])
    };
    let hidden = ControllerSnapshot {
        hidden: true,
        ..pad()
    };
    let v = Shell::new(on_a_mac(hidden, None)).view();
    assert!(!v.show_windows_options && v.labels.autostart == "Open at login");
    let g = v.gamepad.unwrap();
    assert!(g.notices.is_empty()); // no helper, no HidHide
    assert!(
        g.details
            .iter()
            .any(|d| d.value == "Games get no input from it")
    );
    for language in [
        LanguageChoice::English,
        LanguageChoice::Indonesian,
        LanguageChoice::Chinese,
        LanguageChoice::Japanese,
    ] {
        let mut shell = Shell::new(on_a_mac(pad(), None));
        shell.send(Event::SetLanguage(language));
        let g = shown(&shell);
        let seen = format!("{} {} {:?}", g.output_detail, g.activation, g.details);
        assert!(
            !seen.contains("Input ") && !seen.contains("Windows"),
            "{seen}"
        );
    }

    let waiting = ControllerSnapshot {
        status: Status::WaitingForDriver,
        ..pad()
    };
    let shell = Shell::new(on_a_mac(waiting.clone(), Some(Problem::NoOjd)));
    let n = shown(&shell).notices[0].clone();
    assert_eq!(n.action, NoticeAction::InstallVirtualPad);
    assert_eq!(n.action_label, "Get OpenJoystickDriver");
    // Being opened, so there is nothing to click.
    let shell = Shell::new(on_a_mac(waiting, Some(Problem::OjdNotRunning)));
    let n = shown(&shell).notices[0].clone();
    assert_eq!((n.action, n.tone), (NoticeAction::None, Tone::Warning));
}

#[test]
fn credits_name_what_this_system_uses() {
    let on = |windows| {
        let mut shell = Shell::new(Snapshot {
            windows,
            ..with(vec![])
        });
        assert!(shell.view().credits.is_none());
        shell.send(Event::SelectTab(Tab::Licences));
        let c = shell.view().credits.unwrap();
        let all = c.included.iter().chain(&c.separate);
        assert!(all.clone().all(|x| x.address.starts_with("https://")));
        let names: Vec<_> = all.map(|x| x.name.clone()).collect();
        names.join(" ")
    };
    let (windows, mac) = (on(true), on(false));
    assert!(windows.contains("ViGEmBus HidHide") && windows.contains("vigem-rust"));
    assert!(mac.ends_with("Lucide OpenJoystickDriver"));
}

/// Everything the page names is in the file that has the texts.
#[test]
fn the_notices_have_the_texts_of_the_credits() {
    let notices = include_str!("../../../THIRD_PARTY_NOTICES.md");
    for name in [
        "Avalonia",
        "SkiaSharp",
        "HarfBuzzSharp",
        "Microsoft.NETCore.App.Runtime",
        "SDL",
        "SDL_GameControllerDB",
        "crux_core",
        "boltffi",
        "Rust standard library",
        "Geist",
        "Lucide",
        "vigem-rust",
    ] {
        assert!(notices.contains(&format!("\n| [{name}")), "{name}");
    }
}
