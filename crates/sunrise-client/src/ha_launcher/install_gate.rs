//! One gate per catalog worker. Pause/cancel and the first publish decision share
//! one lock. No lock is held during network, archive, or filesystem operations.
use std::path::Path;
use std::sync::{Condvar, Mutex, MutexGuard};

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
enum Phase {
    #[default]
    Running,
    Paused,
    Cancelled,
    Publishing,
}

#[derive(Default)]
pub(super) struct InstallGate {
    phase: Mutex<Phase>,
    wake: Condvar,
}

impl InstallGate {
    fn lock(&self) -> MutexGuard<'_, Phase> {
        self.phase.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(super) fn controls_enabled(&self) -> bool {
        matches!(*self.lock(), Phase::Running | Phase::Paused)
    }
    pub(super) fn paused(&self) -> bool {
        *self.lock() == Phase::Paused
    }
    pub(super) fn cancelled(&self) -> bool {
        *self.lock() == Phase::Cancelled
    }
    pub(super) fn toggle_pause(&self) {
        let mut phase = self.lock();
        *phase = match *phase {
            Phase::Running => Phase::Paused,
            Phase::Paused => Phase::Running,
            _ => return,
        };
        self.wake.notify_all();
    }
    pub(super) fn cancel(&self) {
        let mut phase = self.lock();
        if matches!(*phase, Phase::Running | Phase::Paused) {
            *phase = Phase::Cancelled;
            self.wake.notify_all();
        }
    }
    pub(super) fn checkpoint(&self) -> Result<(), String> {
        self.ready().map(drop)
    }
    fn ready(&self) -> Result<MutexGuard<'_, Phase>, String> {
        let phase = self
            .wake
            .wait_while(self.lock(), |state| *state == Phase::Paused)
            .unwrap_or_else(|e| e.into_inner());
        if *phase == Phase::Cancelled {
            return Err("Download cancelled.".into());
        }
        Ok(phase)
    }
    /// After the first file or dependency is committed, this is a non-cancellable
    /// operation. Subsequent files in the same install may pass the same gate.
    pub(super) fn publish(&self) -> Result<(), String> {
        *self.ready()? = Phase::Publishing;
        Ok(())
    }
    pub(super) fn publish_import(&self, stage: &Path, destination: &Path) -> Result<(), String> {
        self.publish()?;
        if destination.exists() {
            std::fs::copy(destination, destination.with_extension("smod.previous"))
                .map_err(|e| e.to_string())?;
        }
        std::fs::rename(stage, destination).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::{Arc, Barrier},
    };

    #[test]
    fn cancelled_import_preserves_both_files_and_cannot_be_revived() {
        let root = std::env::temp_dir().join(format!("kyorin-import-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let target = root.join("fixture.smod");
        let previous = target.with_extension("smod.previous");
        let stage = root.join("import.partial");
        fs::write(&target, b"current").unwrap();
        fs::write(&previous, b"backup").unwrap();
        fs::write(&stage, b"request").unwrap();
        let gate = Arc::new(InstallGate::default());
        let barrier = Arc::new(Barrier::new(2));
        gate.toggle_pause();
        let worker = {
            let (gate, barrier, stage, target) =
                (gate.clone(), barrier.clone(), stage.clone(), target.clone());
            std::thread::spawn(move || {
                barrier.wait();
                gate.publish_import(&stage, &target)
            })
        };
        barrier.wait();
        gate.cancel();
        gate.toggle_pause();
        assert!(worker.join().unwrap().is_err());
        assert_eq!(fs::read(&target).unwrap(), b"current");
        assert_eq!(fs::read(&previous).unwrap(), b"backup");
        assert!(!gate.controls_enabled());
        let next = InstallGate::default();
        next.publish_import(&stage, &target).unwrap();
        next.cancel();
        assert!(!next.cancelled());
        assert!(gate.checkpoint().is_err());
        assert_eq!(fs::read(&target).unwrap(), b"request");
        assert_eq!(fs::read(&previous).unwrap(), b"current");
        fs::remove_file(target).unwrap();
        fs::remove_file(previous).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
