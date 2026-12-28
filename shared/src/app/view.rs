//! What the shell renders. Display-ready: texts are final and in Indonesian.

use facet::Facet;
use serde::{Deserialize, Serialize};

use super::{Appearance, Model, Tab};
use crate::domain::button_changes;
use crate::domain::recorder::STEPS;
use crate::domain::settings::{StickSettings, Theme};
use crate::engine::{ControllerSnapshot, LayoutSource, Snapshot, Status};

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub enum Tone {
    #[default]
    Muted,
    Success,
    Warning,
    Error,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum NoticeAction {
    None,
    InstallVirtualPad,
    InstallHidHide,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct NoticeView {
    pub tone: Tone,
    pub title: String,
    pub text: String,
    pub action: NoticeAction,
    pub action_label: String,
}

/// The controller picture, exactly as games see it. Triggers 0..255, sticks -32767..32767, up positive.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PadView {
    /// `XInput` button bits.
    pub buttons: u32,
    pub left_trigger: u32,
    pub right_trigger: u32,
    pub left_x: i32,
    pub left_y: i32,
    pub right_x: i32,
    pub right_y: i32,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct WizardView {
    pub step: String,
    pub prompt: String,
    /// Empty when there is nothing to say.
    pub message: String,
    pub done_steps: u32,
    pub total_steps: u32,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ChangeView {
    pub target: String,
    pub text: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StickView {
    pub sensitivity_percent: u32,
    pub invert_horizontal: bool,
    pub invert_vertical: bool,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CustomizeView {
    pub prompt: String,
    /// Empty when there is nothing to say.
    pub message: String,
    /// The Xbox button waiting for a press, or empty.
    pub waiting_for: String,
    pub changes: Vec<ChangeView>,
    pub left: StickView,
    pub right: StickView,
    pub can_reset: bool,
}

/// What the lower part of a card shows.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum CardMode {
    /// Only the name and status.
    Compact,
    Live,
    Wizard,
    Customize,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ControllerView {
    pub key: String,
    pub name: String,
    pub status: String,
    pub tone: Tone,
    /// The player badge, or empty.
    pub player: String,
    pub mode: CardMode,
    pub show_convert_switch: bool,
    pub convert: bool,
    /// Empty unless the layout is a guess the player should check.
    pub guess_notice: String,
    pub pad: PadView,
    pub deadzone_percent: u32,
    pub vibration: bool,
    pub can_use_automatic_layout: bool,
    pub wizard: Option<WizardView>,
    pub customize: Option<CustomizeView>,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewModel {
    pub tab: Tab,
    pub appearance: Appearance,
    pub version: String,
    pub active: bool,
    pub title: String,
    pub subtitle: String,
    pub tray_text: String,
    pub notices: Vec<NoticeView>,
    /// Both empty when there are controllers.
    pub empty_title: String,
    pub empty_text: String,
    pub controllers: Vec<ControllerView>,
    /// Options that only exist where conversion works.
    pub show_windows_options: bool,
    pub autostart: bool,
    pub hide_original: bool,
    pub copy_report_label: String,
}

pub(super) fn view(model: &Model) -> ViewModel {
    let s = &model.snapshot;
    let (title, subtitle) = headline(model);
    let (empty_title, empty_text) = if !model.ready
        || !s.controllers.is_empty()
        || s.failure.is_some()
    {
        ("", "")
    } else if s.active {
        (
            "Hubungkan kontroler",
            "Sambungkan lewat Bluetooth atau colok kabelnya. Kontroler D-Input otomatis diubah menjadi Xbox.",
        )
    } else {
        (
            "Belum ada kontroler",
            "Kontroler yang terhubung akan muncul di sini.",
        )
    };
    ViewModel {
        tab: model.tab,
        appearance: match s.theme {
            Theme::System => Appearance::System,
            Theme::Light => Appearance::Light,
            Theme::Dark => Appearance::Dark,
        },
        version: format!("Versi {}", env!("CARGO_PKG_VERSION")),
        active: s.active,
        title,
        subtitle,
        tray_text: format!(
            "Rs Controller: {}",
            if s.active { "aktif" } else { "nonaktif" }
        ),
        notices: if model.ready { notices(s) } else { Vec::new() },
        empty_title: empty_title.into(),
        empty_text: empty_text.into(),
        controllers: s
            .controllers
            .iter()
            .map(|c| card(c, model.customizing.as_deref() == Some(&c.key)))
            .collect(),
        show_windows_options: s.converts,
        autostart: s.autostart,
        hide_original: s.hide_original,
        copy_report_label: if model.copied {
            "Tersalin"
        } else {
            "Salin laporan"
        }
        .into(),
    }
}

fn converting(s: &Snapshot) -> usize {
    s.controllers
        .iter()
        .filter(|c| c.status == Status::Converting)
        .count()
}

fn headline(model: &Model) -> (String, String) {
    let s = &model.snapshot;
    let (title, subtitle) = if s.failure.is_some() {
        (
            "Input kontroler berhenti",
            "Kontroler asli sudah dikembalikan ke Windows.",
        )
    } else if !model.ready {
        ("Rs Controller", "Memulai…")
    } else if !s.active {
        (
            "Nonaktif",
            if s.hide_problem.is_some() {
                ""
            } else {
                "Kontroler bekerja seperti biasa di Windows. Tidak ada yang diubah atau disembunyikan."
            },
        )
    } else if converting(s) > 0 {
        return (
            format!("{} kontroler jadi Xbox", converting(s)),
            "Semua game melihatnya sebagai kontroler Xbox 360.".into(),
        );
    } else {
        ("Aktif", "Menunggu kontroler D-Input.")
    };
    (title.into(), subtitle.into())
}

fn notices(s: &Snapshot) -> Vec<NoticeView> {
    let notice = |tone, title: &str, text: String| NoticeView {
        tone,
        title: title.into(),
        text,
        action: NoticeAction::None,
        action_label: String::new(),
    };
    let mut all = Vec::new();
    if let Some(failure) = &s.failure {
        all.push(notice(
            Tone::Error,
            "Tutup lalu buka lagi Rs Controller",
            format!("Kalau terulang, pakai Salin laporan. ({failure})"),
        ));
    }
    if !s.converts {
        all.push(notice(Tone::Muted, "Mode pratinjau", "Mengubah kontroler hanya bisa di Windows. Input terlihat di sini, tetapi tidak dikirim ke game.".into()));
    }
    if let Some(problem) = &s.driver_problem {
        all.push(NoticeView {
            action: NoticeAction::InstallVirtualPad,
            action_label: "Pasang driver".into(),
            ..notice(Tone::Warning, "Driver diperlukan", problem.clone())
        });
    }
    let hiding = s.active && s.hide_original;
    if let Some(problem) = &s.hide_problem {
        let title = if hiding {
            "Kontroler asli tidak bisa disembunyikan"
        } else {
            "Kontroler asli masih tersembunyi"
        };
        let retry = if hiding {
            ""
        } else {
            " Dicoba lagi otomatis setiap beberapa detik."
        };
        all.push(notice(Tone::Warning, title, format!("{problem}{retry}")));
    } else if s.converts && hiding && !s.hidhide_installed && converting(s) > 0 {
        all.push(NoticeView {
            action: NoticeAction::InstallHidHide,
            action_label: "Pasang HidHide".into(),
            ..notice(
                Tone::Warning,
                "Tombol bisa terbaca dua kali",
                "Game masih melihat kontroler aslinya juga. HidHide mengatasinya. Restart PC setelah memasangnya.".into(),
            )
        });
    }
    all
}

fn card(c: &ControllerSnapshot, customizing: bool) -> ControllerView {
    let (status, tone) = match c.status {
        Status::Preparing => ("Membaca kontroler…", Tone::Muted),
        Status::Converting => ("D-Input, dikirim ke game sebagai Xbox", Tone::Success),
        Status::AlreadyXInput => ("Sudah X-Input, tidak perlu diubah", Tone::Success),
        Status::WaitingForDriver => ("Menunggu driver kontroler virtual", Tone::Warning),
        Status::Off => ("Tidak diubah", Tone::Muted),
        Status::Paused => (
            "D-Input, dipakai langsung oleh Windows dan game",
            Tone::Muted,
        ),
    };
    let convert = matches!(c.status, Status::Converting | Status::WaitingForDriver);
    let readable = convert || c.status == Status::Off;
    let mode = if !readable {
        CardMode::Compact
    } else if c.wizard.is_some() {
        CardMode::Wizard
    } else if customizing {
        CardMode::Customize
    } else {
        CardMode::Live
    };
    let guessed = convert
        && c.layout == LayoutSource::Guessed
        && matches!(mode, CardMode::Live | CardMode::Customize);
    let r = &c.report;
    ControllerView {
        key: c.key.clone(),
        name: c.name.clone(),
        status: status.into(),
        tone,
        player: c.slot.map(|s| format!("Pemain {}", s + 1)).unwrap_or_default(),
        mode,
        show_convert_switch: readable,
        convert,
        guess_notice: if guessed {
            "Model ini belum dikenal, jadi susunan tombolnya perkiraan. Tekan semua tombol dan cocokkan dengan gambar. Perbaiki satu tombol di Sesuaikan, atau pilih Atur semua tombol kalau banyak yang salah."
        } else {
            ""
        }
        .into(),
        pad: PadView {
            buttons: r.buttons.into(),
            left_trigger: r.left_trigger.into(),
            right_trigger: r.right_trigger.into(),
            left_x: r.left_x.into(),
            left_y: r.left_y.into(),
            right_x: r.right_x.into(),
            right_y: r.right_y.into(),
        },
        deadzone_percent: percent(c.deadzone),
        vibration: c.vibration,
        can_use_automatic_layout: c.layout == LayoutSource::Custom,
        wizard: c.wizard.as_ref().map(|w| WizardView {
            step: format!("Langkah {} dari {}", w.index + 1, STEPS.len()),
            prompt: STEPS.get(w.index).map_or("", |s| s.prompt).into(),
            message: w.message.clone().unwrap_or_default(),
            done_steps: u32::try_from(w.index).unwrap_or_default(),
            total_steps: u32::try_from(STEPS.len()).unwrap_or_default(),
        }),
        customize: (mode == CardMode::Customize).then(|| customize(c)),
    }
}

fn customize(c: &ControllerSnapshot) -> CustomizeView {
    let stick = |s: &StickSettings| StickView {
        sensitivity_percent: percent(s.sensitivity),
        invert_horizontal: s.invert_x,
        invert_vertical: s.invert_y,
    };
    let plain = StickSettings::default();
    CustomizeView {
        prompt: match &c.waiting_for {
            Some(target) => format!(
                "Tekan tombol yang ingin dipakai untuk {}",
                button_changes::label(target)
            ),
            None => "Klik tombol di gambar untuk mengubahnya".into(),
        },
        message: c.change_message.clone().unwrap_or_default(),
        waiting_for: c.waiting_for.clone().unwrap_or_default(),
        changes: c
            .changes
            .iter()
            .map(|x| ChangeView {
                target: x.target.clone(),
                text: x.text.clone(),
            })
            .collect(),
        left: stick(&c.left_stick),
        right: stick(&c.right_stick),
        can_reset: !c.changes.is_empty() || c.left_stick != plain || c.right_stick != plain,
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped first
fn percent(v: f64) -> u32 {
    (v * 100.0).round().clamp(0.0, 1000.0) as u32
}
