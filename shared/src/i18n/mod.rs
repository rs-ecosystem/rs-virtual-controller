//! Every word the player reads, in every language. A language without one of them does not compile.
//!
//! `{0}` and `{1}` are filled in by [`fill`]. The shell gets its own words with the view, as
//! [`Labels`], so it has no text of its own.

mod en;
mod id;
mod ja;
mod zh;

use facet::Facet;
use serde::{Deserialize, Serialize};

use crate::domain::settings::Language;

/// Defines a set of texts, and a way to look at all of them for the tests.
macro_rules! texts {
    ($(#[$doc:meta])* $name:ident { $($field:ident,)* }) => {
        $(#[$doc])*
        pub struct $name {
            $(pub $field: &'static str,)*
        }

        impl $name {
            #[cfg(test)]
            fn all(&self) -> Vec<(&'static str, &'static str)> {
                vec![$((stringify!($field), self.$field),)*]
            }
        }
    };
}

macro_rules! labels {
    ($($field:ident,)*) => {
        texts!(
            /// The fixed words of the shell.
            LabelTexts { $($field,)* }
        );

        /// The fixed words of the shell, in the language of the player.
        #[derive(Facet, Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
        pub struct Labels {
            $(pub $field: String,)*
        }

        impl From<&LabelTexts> for Labels {
            fn from(t: &LabelTexts) -> Self {
                Self { $($field: t.$field.into(),)* }
            }
        }
    };
}

texts!(
    /// The words the core puts together.
    Texts {
        connected,
        virtual_on,
        virtual_failed,
        unreadable,
        reconnecting,
        preparing,
        usb,
        bluetooth,
        receiver,
        starting,
        starting_text,
        connect,
        connect_text,
        tray_off,
        tray_none,
        tray_count,
        version,
        player,
        gamepads,
        gamepads_count,
        serial_short,
        copy_report,
        copied,
        failure,
        failure_text,
        restart,
        restart_text,
        restart_action,
        still_hidden,
        retrying,
        blocked,
        blocked_text,
        no_virtual,
        install_driver,
        unmatched,
        unmatched_text,
        partly_read,
        partly_read_text,
        not_hidden,
        not_hidden_text,
        double,
        double_text,
        install_hidhide,
        behind,
        behind_text,
        low_battery,
        low_battery_text,
        helper,
        helper_text,
        allow,
        switched_off,
        switched_off_text,
        turn_on,
        p_no_driver,
        p_old_driver,
        p_silent_driver,
        p_driver_failed,
        p_hidhide_busy,
        p_hidhide_failed,
        p_no_path,
        xbox_detail_mac,
        playstation_detail_mac,
        p_no_ojd,
        p_old_ojd,
        p_ojd_starting,
        get_ojd,
        p_in_use,
        visible_silent,
        hide_original_detail_mac,
        autostart_mac,
        autostart_detail_mac,
        battery_short,
        activation_on,
        activation_failed,
        activation_replug,
        activation_wait,
        activation_off,
        an_xbox,
        a_playstation,
        xbox_detail,
        playstation_detail,
        guess,
        guess_here,
        d_model,
        d_connection,
        d_battery,
        d_charging,
        charging,
        discharging,
        d_read,
        d_inputs,
        inputs,
        d_layout,
        layout_known,
        layout_guess,
        layout_custom,
        layout_changed,
        d_motion,
        gyroscope,
        accelerometer,
        d_touchpad,
        touch_points,
        d_vibration,
        vibration_yes,
        vibration_triggers,
        d_light,
        light_yes,
        d_visible,
        visible_hidden,
        visible_yes,
        d_serial,
        d_id,
        d_firmware,
        cross,
        circle,
        square,
        triangle,
        up,
        down,
        left,
        right,
        stick_press,
        dpad,
        left_stick,
        right_stick,
        part,
        buttons,
        shoulders,
        in_button,
        in_axis,
        in_axis_full,
        in_hat,
        in_known,
        in_none,
        pick,
        press_for,
        pull_for,
        push_for,
        press_now,
        n_swapped,
        n_uses,
        n_cleared,
        n_lost,
        list_join,
        n_nothing,
        n_unclear,
        n_stick,
        touchpad_click,
        paddle,
        extra,
        no_contact,
        contacts,
        orientation,
        sensors_note,
        rate,
        rate_wait,
        m_rest,
        m_circle,
        m_triggers,
        m_gyro,
        o_done,
        o_still,
        o_further,
        calibrated,
    }
);

labels!(
    settings,
    no_gamepads,
    show_problem,
    virtual_controller,
    show_as,
    deadzone,
    vibration,
    vibration_detail,
    customize,
    test,
    details,
    done,
    cancel,
    back,
    mapping,
    reset,
    reset_all,
    choose_input,
    not_set,
    left_stick,
    right_stick,
    sensitivity,
    invert_vertical,
    invert_horizontal,
    sensitivity_hint,
    buttons,
    additional_buttons,
    sticks,
    triggers,
    dpad,
    touchpad,
    motion,
    gyroscope,
    accelerometer,
    recentre,
    turn_on_sensors,
    battery,
    report_rate,
    vibrate_light,
    vibrate_strong,
    raw_input,
    raw_hint,
    calibration,
    calibration_text,
    measure_rest,
    measure_circle,
    measure_triggers,
    measure_gyro,
    main_switch_detail,
    hide_original,
    hide_original_detail,
    replugging,
    replugging_detail,
    app,
    autostart,
    autostart_detail,
    theme,
    theme_system,
    theme_light,
    theme_dark,
    language,
    help,
    report,
    report_detail,
    uninstall,
    uninstall_title,
    uninstall_detail,
    licences,
    licences_detail,
    open,
    licence_own,
    source_code,
    licence_texts,
    credits_included,
    credits_separate,
    trademarks,
    tray_active,
    tray_open,
    tray_quit,
);

#[must_use]
pub fn texts(language: Language) -> &'static Texts {
    match language {
        Language::English => &en::TEXTS,
        Language::Indonesian => &id::TEXTS,
        Language::Chinese => &zh::TEXTS,
        Language::Japanese => &ja::TEXTS,
    }
}

#[must_use]
pub fn labels(language: Language) -> Labels {
    match language {
        Language::English => &en::LABELS,
        Language::Indonesian => &id::LABELS,
        Language::Chinese => &zh::LABELS,
        Language::Japanese => &ja::LABELS,
    }
    .into()
}

/// Puts the values in place of `{0}`, `{1}` and so on. What is in a value is left alone.
#[must_use]
pub fn fill(template: &str, values: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let end = after.find('}').unwrap_or(after.len());
        if let Some(value) = after[..end].parse().ok().and_then(|i: usize| values.get(i)) {
            out.push_str(value);
        }
        rest = after.get(end + 1..).unwrap_or("");
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [(&Texts, &LabelTexts); 4] = [
        (&en::TEXTS, &en::LABELS),
        (&id::TEXTS, &id::LABELS),
        (&zh::TEXTS, &zh::LABELS),
        (&ja::TEXTS, &ja::LABELS),
    ];

    fn places(text: &str) -> Vec<char> {
        let mut found: Vec<char> = text
            .match_indices('{')
            .filter_map(|(i, _)| text[i + 1..].chars().next())
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn every_language_has_every_text_with_the_same_places() {
        for (texts, labels) in ALL {
            let english = ALL[0].0.all().into_iter().chain(ALL[0].1.all());
            for ((name, text), (_, expected)) in
                texts.all().into_iter().chain(labels.all()).zip(english)
            {
                assert!(!text.trim().is_empty(), "{name}");
                assert_eq!(places(text), places(expected), "{name}: {text}");
            }
        }
    }

    #[test]
    fn values_are_put_in_place_once() {
        assert_eq!(fill("{1} and {0}", &["a", "{1}"]), "{1} and a");
        assert_eq!(fill("plain", &["x"]), "plain");
        assert_eq!(fill("{0}{7}", &["x"]), "x");
    }
}
