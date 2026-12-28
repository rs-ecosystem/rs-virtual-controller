//! Hides physical controllers from other programs so games see only the virtual one.
//! Everything it changes is written to a state file first, so a crash can be undone afterwards.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::store::write_atomic;
use crate::domain::problem::Problem;

/// The program was called this before version 0.5, and may still be on `HidHide`'s list.
const OLD_PROGRAM: &str = "RsController.exe";

type Result<T> = std::result::Result<T, Problem>;

/// The parts of `HidHide`'s configuration this app reads and writes.
#[allow(clippy::missing_errors_doc)]
pub trait HidHideSession {
    /// When true, the application list blocks the listed apps instead of allowing them.
    fn applications_inverted(&self) -> Result<bool>;
    fn active(&self) -> Result<bool>;
    fn set_active(&mut self, on: bool) -> Result<()>;
    fn applications(&self) -> Result<Vec<String>>;
    fn set_applications(&mut self, list: &[String]) -> Result<()>;
    fn hidden(&self) -> Result<Vec<String>>;
    fn set_hidden(&mut self, list: &[String]) -> Result<()>;
}

/// `Ok(None)` when `HidHide` is not installed.
pub type OpenSession = Box<dyn Fn() -> Result<Option<Box<dyn HidHideSession>>> + Send>;
/// Called with true before anything is hidden, and with false once nothing is left to undo.
pub type HidingChanged = Box<dyn Fn(bool) + Send>;

/// The JSON names match version 0.1, so either version can clean up after the other.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct State {
    hidden: Vec<String>,
    activated: bool,
}

impl State {
    fn is_empty(&self) -> bool {
        self.hidden.is_empty() && !self.activated
    }
}

pub struct DeviceHider {
    open: OpenSession,
    state_path: PathBuf,
    /// This program's path as `HidHide` sees it.
    app: Option<String>,
    changed: HidingChanged,
    state: State,
    last_error: Option<Problem>,
}

impl DeviceHider {
    #[must_use]
    pub fn new(
        open: OpenSession,
        state_path: PathBuf,
        app: Option<String>,
        changed: HidingChanged,
    ) -> Self {
        let state = std::fs::read_to_string(&state_path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self {
            open,
            state_path,
            app,
            changed,
            state,
            last_error: None,
        }
    }

    /// The last problem talking to `HidHide`.
    #[must_use]
    pub fn last_error(&self) -> Option<&Problem> {
        self.last_error.as_ref()
    }

    /// True if `HidHide` is installed, even if another program is using it right now.
    #[must_use]
    pub fn is_installed(&self) -> bool {
        !matches!((self.open)(), Ok(None))
    }

    /// True if there is something to undo.
    #[must_use]
    pub fn has_changes(&self) -> bool {
        !self.state.is_empty()
    }

    /// The devices this app has hidden.
    #[must_use]
    pub fn hidden(&self) -> Vec<String> {
        self.state.hidden.clone()
    }

    /// Lets this app keep seeing controllers after they are hidden. Must run before any are opened.
    pub fn allow_this_app(&mut self) -> bool {
        self.run(|me, session| me.allow(session))
    }

    fn allow(&self, session: &mut dyn HidHideSession) -> Result<()> {
        let app = self.app.as_deref().ok_or(Problem::UnknownProgramPath)?;
        let mut apps = session.applications()?;
        let listed = contains(&apps, app);
        if session.applications_inverted()? {
            if listed {
                apps.retain(|a| !same(a, app));
                session.set_applications(&apps)?;
            }
        } else {
            let before = apps.len();
            apps.retain(|a| !same(file_name(a), OLD_PROGRAM));
            if !listed {
                apps.push(app.into());
            }
            if !listed || apps.len() != before {
                session.set_applications(&apps)?;
            }
        }
        Ok(())
    }

    pub fn hide(&mut self, id: &str) -> bool {
        self.run(|me, session| {
            // Hiding a controller this app may not open itself would cut the player off completely.
            me.allow(session)?;
            let mut hidden = session.hidden()?;
            // An entry the user added themselves is left alone and never removed by this app.
            let (add, activate) = (!contains(&hidden, id), !session.active()?);
            let mut next = me.state.clone();
            next.activated |= activate;
            if add && !contains(&next.hidden, id) {
                next.hidden.push(id.into());
            }
            if !next.is_empty() {
                (me.changed)(true);
            }
            if add || activate {
                me.save(next)?;
            }
            if add {
                hidden.push(id.into());
                session.set_hidden(&hidden)?;
            }
            if activate {
                session.set_active(true)?;
            }
            Ok(())
        })
    }

    pub fn unhide(&mut self, id: &str) -> bool {
        if !contains(&self.state.hidden, id) {
            return true;
        }
        self.run(|me, session| {
            session.set_hidden(&without(session.hidden()?, &[id.into()]))?;
            let mut next = me.state.clone();
            next.hidden.retain(|h| !same(h, id));
            me.save(next)
        })
    }

    /// Undoes every change made by this app, including ones left behind by a crash.
    pub fn restore_all(&mut self) -> bool {
        if self.state.is_empty() {
            return true;
        }
        self.run(|me, session| {
            if !me.state.hidden.is_empty() {
                session.set_hidden(&without(session.hidden()?, &me.state.hidden))?;
            }
            if me.state.activated {
                session.set_active(false)?;
            }
            me.save(State::default())
        })
    }

    /// Takes this app off `HidHide`'s application list, with every other copy that has the same
    /// file name: before there was an installer, it could be started from anywhere.
    pub fn forget_this_app(&mut self) -> bool {
        self.run(|me, session| {
            let Some(name) = me.app.as_deref().map(file_name) else {
                return Ok(());
            };
            let apps = session.applications()?;
            let ours = |a: &String| [name, OLD_PROGRAM].iter().any(|n| same(file_name(a), n));
            // An inverted list blocks apps, so an entry there was made by the user.
            if session.applications_inverted()? || !apps.iter().any(ours) {
                return Ok(());
            }
            let others: Vec<String> = apps.iter().filter(|a| !ours(a)).cloned().collect();
            session.set_applications(&others)
        })
    }

    fn save(&mut self, state: State) -> Result<()> {
        let text = serde_json::to_string(&state).map_err(|e| e.to_string())?;
        write_atomic(&self.state_path, &text).map_err(|e| e.to_string())?;
        self.state = state;
        if self.state.is_empty() {
            (self.changed)(false);
        }
        Ok(())
    }

    fn run(
        &mut self,
        action: impl FnOnce(&mut Self, &mut dyn HidHideSession) -> Result<()>,
    ) -> bool {
        let result = match (self.open)() {
            Ok(Some(mut session)) => action(self, session.as_mut()),
            Ok(None) => return false,
            Err(e) => Err(e),
        };
        self.last_error = result.err();
        self.last_error.is_none()
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}
fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}
fn contains(list: &[String], item: &str) -> bool {
    list.iter().any(|x| same(x, item))
}
fn without(mut list: Vec<String>, remove: &[String]) -> Vec<String> {
    list.retain(|x| !contains(remove, x));
    list
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Default)]
    pub(crate) struct Driver {
        pub(crate) hidden: Vec<String>,
        pub(crate) apps: Vec<String>,
        pub(crate) active: bool,
        pub(crate) inverted: bool,
        /// This many more attempts to open it fail.
        pub(crate) busy: u32,
        pub(crate) fail_writes: bool,
    }
    pub(crate) type Shared = Arc<Mutex<Driver>>;
    struct Session(Shared);

    impl HidHideSession for Session {
        fn applications_inverted(&self) -> Result<bool> {
            Ok(self.0.lock().unwrap().inverted)
        }
        fn active(&self) -> Result<bool> {
            Ok(self.0.lock().unwrap().active)
        }
        fn set_active(&mut self, on: bool) -> Result<()> {
            self.0.lock().unwrap().active = on;
            Ok(())
        }
        fn applications(&self) -> Result<Vec<String>> {
            Ok(self.0.lock().unwrap().apps.clone())
        }
        fn set_applications(&mut self, list: &[String]) -> Result<()> {
            self.0.lock().unwrap().apps = list.to_vec();
            Ok(())
        }
        fn hidden(&self) -> Result<Vec<String>> {
            Ok(self.0.lock().unwrap().hidden.clone())
        }
        fn set_hidden(&mut self, list: &[String]) -> Result<()> {
            let mut d = self.0.lock().unwrap();
            if d.fail_writes {
                return Err("busy".into());
            }
            d.hidden = list.to_vec();
            Ok(())
        }
    }

    pub(crate) fn opener(driver: &Shared) -> OpenSession {
        let driver = driver.clone();
        Box::new(move || {
            let mut d = driver.lock().unwrap();
            if d.busy > 0 {
                d.busy -= 1;
                return Err("busy".into());
            }
            Ok(Some(Box::new(Session(driver.clone()))))
        })
    }

    const APP: &str = r"\Device\HarddiskVolume3\RsVirtualController.exe";
    const PAD: &str = r"HID\PAD\1";
    const OTHER: &str = r"HID\USERS-OWN\1";

    struct Fixture {
        dir: tempfile::TempDir,
        driver: Shared,
        calls: Arc<Mutex<Vec<(bool, usize)>>>,
    }
    impl Fixture {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
                driver: Shared::default(),
                calls: Arc::default(),
            }
        }
        fn hider(&self) -> DeviceHider {
            let (calls, driver) = (self.calls.clone(), self.driver.clone());
            let changed = Box::new(move |on| {
                calls
                    .lock()
                    .unwrap()
                    .push((on, driver.lock().unwrap().hidden.len()))
            });
            DeviceHider::new(
                opener(&self.driver),
                self.dir.path().join("hidden-devices.json"),
                Some(APP.into()),
                changed,
            )
        }
        fn with<T>(&self, f: impl FnOnce(&mut Driver) -> T) -> T {
            f(&mut self.driver.lock().unwrap())
        }
    }

    #[test]
    fn hiding_allows_this_app_and_turns_the_driver_on() {
        let f = Fixture::new();
        assert!(f.hider().hide(PAD));
        f.with(|d| {
            assert_eq!(
                (&d.apps[..], &d.hidden[..], d.active),
                (&[APP.into()][..], &[PAD.into()][..], true)
            )
        });
    }

    #[test]
    fn the_program_with_the_old_name_is_replaced_on_the_list() {
        let f = Fixture::new();
        let other = r"\Device\HarddiskVolume3\Steam\steam.exe";
        let old = r"\Device\HarddiskVolume3\Rs Controller\RsController.exe";
        f.with(|d| d.apps = vec![old.into(), other.into()]);
        assert!(f.hider().allow_this_app());
        f.with(|d| assert_eq!(d.apps, [other, APP]));
        assert!(f.hider().allow_this_app());
        f.with(|d| assert_eq!(d.apps, [other, APP]));
    }

    #[test]
    fn restore_removes_only_our_own_changes() {
        let f = Fixture::new();
        f.with(|d| d.hidden = vec![OTHER.into()]);
        let mut h = f.hider();
        assert!(h.hide(PAD) && h.hide(OTHER) && h.restore_all());
        f.with(|d| assert_eq!((&d.hidden[..], d.active), (&[OTHER.into()][..], false)));
    }

    #[test]
    fn driver_stays_on_if_the_user_had_it_on() {
        let f = Fixture::new();
        f.with(|d| d.active = true);
        let mut h = f.hider();
        assert!(h.hide(PAD) && h.restore_all());
        assert!(f.with(|d| d.active));
    }

    #[test]
    fn a_crash_is_cleaned_up_by_the_next_run() {
        let f = Fixture::new();
        f.hider().hide(PAD);
        assert!(f.hider().restore_all());
        f.with(|d| assert!(d.hidden.is_empty() && !d.active));
    }

    #[test]
    fn cleans_up_after_version_0_1() {
        let f = Fixture::new();
        f.with(|d| (d.hidden, d.active) = (vec![PAD.into()], true));
        std::fs::write(
            f.dir.path().join("hidden-devices.json"),
            r#"{"Hidden":["HID\\PAD\\1"],"Activated":true}"#,
        )
        .unwrap();
        assert!(f.hider().restore_all());
        f.with(|d| assert!(d.hidden.is_empty() && !d.active));
    }

    #[test]
    fn protection_is_on_exactly_while_something_is_hidden() {
        let f = Fixture::new();
        let mut h = f.hider();
        h.restore_all();
        assert!(f.calls.lock().unwrap().is_empty());
        h.hide(PAD);
        assert_eq!(*f.calls.lock().unwrap(), [(true, 0)]); // before, so a crash in between is covered
        h.restore_all();
        assert_eq!(*f.calls.lock().unwrap(), [(true, 0), (false, 0)]);
    }

    #[test]
    fn protection_returns_for_a_controller_left_hidden_earlier() {
        let f = Fixture::new();
        f.hider().hide(PAD);
        f.calls.lock().unwrap().clear();
        f.hider().hide(PAD);
        assert_eq!(*f.calls.lock().unwrap(), [(true, 1)]);
    }

    #[test]
    fn uninstalling_takes_every_copy_off_the_list_and_nothing_else() {
        let f = Fixture::new();
        let app = |path: &str| DeviceHider {
            app: Some(path.into()),
            ..f.hider()
        };
        let other = r"\Device\HarddiskVolume3\Steam\steam.exe";
        f.with(|d| {
            d.apps = vec![
                r"\Device\HarddiskVolume3\Downloads\RSVIRTUALCONTROLLER.EXE".into(),
                r"\Device\HarddiskVolume3\Tools\RsController.exe".into(),
                other.into(),
                r"\Device\HarddiskVolume3\Programs\RsVirtualController.exe".into(),
            ];
        });
        assert!(app(r"\Device\HarddiskVolume3\Programs\RsVirtualController.exe").forget_this_app());
        f.with(|d| assert_eq!(d.apps, [other]));

        // An inverted list blocks apps, which only the user can have asked for.
        f.with(|d| (d.inverted, d.apps) = (true, vec![APP.into()]));
        assert!(f.hider().forget_this_app());
        f.with(|d| assert_eq!(d.apps, [APP]));
    }

    #[test]
    fn inverted_list_must_not_contain_this_app() {
        let f = Fixture::new();
        f.with(|d| (d.inverted, d.apps) = (true, vec![APP.into()]));
        f.hider().hide(PAD);
        assert!(f.with(|d| d.apps.is_empty()));
    }

    #[test]
    fn failure_is_reported_and_a_missing_driver_is_not_an_error() {
        let f = Fixture::new();
        f.with(|d| d.fail_writes = true);
        let mut h = f.hider();
        assert!(!h.hide(PAD));
        assert_eq!(h.last_error(), Some(&"busy".into()));
        let mut missing = DeviceHider::new(
            Box::new(|| Ok(None)),
            f.dir.path().join("x.json"),
            Some(APP.into()),
            Box::new(|_| {}),
        );
        assert!(!missing.hide(PAD) && missing.last_error().is_none());
    }
}
