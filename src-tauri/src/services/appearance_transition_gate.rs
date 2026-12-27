use std::sync::{Mutex, TryLockError};

/// Serializes Windows appearance writes shared by tray actions and auto-switch ticks.
#[derive(Debug, Default)]
pub(crate) struct AppearanceTransitionGate {
    lock: Mutex<()>,
}

impl AppearanceTransitionGate {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn run<T>(&self, operation: impl FnOnce() -> T) -> T {
        let _guard = match self.lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        operation()
    }

    pub(crate) fn try_run<T>(&self, operation: impl FnOnce() -> T) -> Option<T> {
        let _guard = match self.lock.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::WouldBlock) => return None,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
        };
        Some(operation())
    }
}

#[cfg(test)]
mod tests {
    use super::AppearanceTransitionGate;
    use std::sync::{mpsc, Arc};
    use std::time::Duration;

    #[test]
    fn serializes_overlapping_appearance_transitions() {
        let gate = Arc::new(AppearanceTransitionGate::new());
        let held = gate.lock_for_test();
        let worker_gate = Arc::clone(&gate);
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            worker_gate.run(|| {
                started_tx.send(()).expect("worker should report start");
                release_rx.recv().expect("test should release worker");
            });
        });

        assert!(started_rx.recv_timeout(Duration::from_millis(20)).is_err());
        drop(held);
        assert!(started_rx.recv_timeout(Duration::from_millis(200)).is_ok());
        assert!(gate.try_run(|| ()).is_none());
        release_tx.send(()).expect("test should release worker");
        worker.join().expect("worker should finish");
        assert!(gate.try_run(|| ()).is_some());
    }
}

#[cfg(test)]
impl AppearanceTransitionGate {
    fn lock_for_test(&self) -> std::sync::MutexGuard<'_, ()> {
        self.lock.lock().expect("test gate should not be poisoned")
    }
}
