//! What the player chose. The JSON names match version 0.1, so its settings file keeps working.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct StickSettings {
    pub invert_x: bool,
    pub invert_y: bool,
    /// Above 1 reacts faster near the centre, below 1 is finer. A full push is always full.
    pub sensitivity: f64,
}

impl StickSettings {
    pub const MIN_SENSITIVITY: f64 = 0.5;
    pub const MAX_SENSITIVITY: f64 = 2.0;
}

impl Default for StickSettings {
    fn default() -> Self {
        Self {
            invert_x: false,
            invert_y: false,
            sensitivity: 1.0,
        }
    }
}

/// Settings of one controller model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ControllerSettings {
    /// A layout recorded by the player.
    pub mapping: Option<String>,
    /// `None` means the app decides.
    pub enabled: Option<bool>,
    pub deadzone: f64,
    /// Passes the vibration games ask for on to the controller.
    pub vibration: bool,
    /// Single-button changes on top of the layout; see [`super::button_changes`].
    pub buttons: BTreeMap<String, String>,
    pub left_stick: StickSettings,
    pub right_stick: StickSettings,
}

impl Default for ControllerSettings {
    fn default() -> Self {
        Self {
            mapping: None,
            enabled: None,
            deadzone: 0.08,
            vibration: true,
            buttons: BTreeMap::new(),
            left_stick: StickSettings::default(),
            right_stick: StickSettings::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    /// Follows the operating system.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppSettings {
    /// The main switch. While false the app leaves every controller alone.
    pub active: bool,
    pub hide_original: bool,
    pub theme: Theme,
    /// By SDL GUID, which identifies the model.
    pub controllers: BTreeMap<String, ControllerSettings>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active: true,
            hide_original: true,
            theme: Theme::System,
            controllers: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_settings_file_from_version_0_1() {
        let old = r#"{
          "HideOriginal": false,
          "Controllers": { "0300abcd": { "Mapping": null, "Enabled": true, "Deadzone": 0.12,
            "Buttons": { "a": "b1", "b": "b0" }, "LeftStick": { "InvertX": false, "InvertY": true, "Sensitivity": 1.5 } } }
        }"#;
        let s: AppSettings = serde_json::from_str(old).unwrap();
        assert!(s.active && !s.hide_original);
        let c = &s.controllers["0300abcd"];
        assert_eq!((c.enabled, c.buttons["a"].as_str()), (Some(true), "b1"));
        // Files from before the setting existed keep vibrating.
        assert!(c.vibration);
        assert!(c.left_stick.invert_y && c.right_stick == StickSettings::default());
        assert_eq!(
            serde_json::from_str::<AppSettings>(&serde_json::to_string(&s).unwrap()).unwrap(),
            s
        );
    }
}
