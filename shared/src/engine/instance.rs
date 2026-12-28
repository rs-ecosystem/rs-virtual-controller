//! Keeps two copies from converting the same controller, and keeps crash clean-up from undoing
//! the work of a copy that has just been started. Both decisions are made under one short lock.

use std::time::{Duration, Instant};

use super::hider::DeviceHider;
use crate::platform::OsLock;

const LOCK_PATIENCE: Duration = Duration::from_secs(10);

pub struct SingleInstance {
    name: String,
}

impl SingleInstance {
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self { name: name.into() }
    }

    /// Returns the ownership to hold for as long as the app runs, or `None` if another copy is
    /// running and does not end within `patience`. The operating system releases it if the process dies.
    #[must_use]
    pub fn try_start(&self, patience: Duration) -> Option<OsLock> {
        // Waits for a clean-up in progress, so this copy starts from a clean state.
        let _gate = self.gate();
        OsLock::take(&format!("{}.SingleInstance", self.name), patience)
    }

    fn gate(&self) -> Option<OsLock> {
        OsLock::take(&format!("{}.Restore", self.name), LOCK_PATIENCE)
    }

    /// Undoes what a dead copy left hidden, retrying while `HidHide` is busy. Does nothing if the
    /// app is running, because it cleans up by itself when it starts. False if something is still hidden.
    #[must_use]
    pub fn restore_after_crash(
        &self,
        create: impl Fn() -> DeviceHider,
        patience: Duration,
        retry: Duration,
    ) -> bool {
        let deadline = Instant::now() + patience;
        loop {
            if let Some(_gate) = self.gate() {
                let Some(_stopped) =
                    OsLock::take(&format!("{}.SingleInstance", self.name), Duration::ZERO)
                else {
                    return true;
                };
                // Created here so it reads what the dead copy last wrote. No error means HidHide is gone.
                let mut hider = create();
                if hider.restore_all() || hider.last_error().is_none() {
                    return true;
                }
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(retry);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::super::hider::tests::{Shared, opener};
    use super::*;

    struct Fixture {
        dir: tempfile::TempDir,
        driver: Shared,
        instance: SingleInstance,
    }
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!(
                "RsTest-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let f = Self {
                dir: tempfile::tempdir().unwrap(),
                driver: Shared::default(),
                instance: SingleInstance::new(&name),
            };
            assert!(f.hider().hide("PAD"));
            f
        }
        fn hider(&self) -> DeviceHider {
            DeviceHider::new(
                opener(&self.driver),
                self.dir.path().join("h.json"),
                Some("app".into()),
                Box::new(|_| {}),
            )
        }
        fn restore(&self, patience: u64) -> bool {
            self.instance.restore_after_crash(
                || self.hider(),
                Duration::from_millis(patience),
                Duration::from_millis(20),
            )
        }
        fn hidden(&self) -> usize {
            self.driver.lock().unwrap().hidden.len()
        }
    }

    #[test]
    fn only_one_copy_runs() {
        let f = Fixture::new();
        let first = f.instance.try_start(Duration::ZERO);
        assert!(first.is_some());
        // Ownership belongs to a thread on Windows, so another thread plays the second copy.
        std::thread::scope(|s| {
            assert!(
                s.spawn(|| f.instance.try_start(Duration::ZERO).is_none())
                    .join()
                    .unwrap()
            )
        });
        drop(first);
        assert!(f.instance.try_start(Duration::ZERO).is_some());
    }

    #[test]
    fn clean_up_leaves_a_running_copy_alone() {
        let f = Fixture::new();
        let _running = f.instance.try_start(Duration::ZERO);
        std::thread::scope(|s| assert!(s.spawn(|| f.restore(0)).join().unwrap()));
        assert_eq!(f.hidden(), 1);
    }

    #[test]
    fn clean_up_retries_while_the_driver_is_busy() {
        let f = Fixture::new();
        f.driver.lock().unwrap().busy = 3;
        assert!(f.restore(5000));
        assert_eq!(f.hidden(), 0);
    }

    #[test]
    fn clean_up_reports_when_it_gives_up() {
        let f = Fixture::new();
        f.driver.lock().unwrap().busy = u32::MAX;
        assert!(!f.restore(60));
        assert_eq!(f.hidden(), 1);
    }
}
