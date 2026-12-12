//! Only the visible catalog page needs thumbnails. Keep one decode in flight
//! and replace the unstarted tail when the user changes category or query.
use super::{IconData, Kind};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

pub(super) type Task = (String, String, Option<String>, Kind);

#[derive(Default)]
struct State {
    active: Option<String>,
    pending: VecDeque<Task>,
    ready: Vec<IconData>,
}

#[derive(Default)]
pub(super) struct Queue(Arc<Mutex<State>>);

impl Queue {
    pub(super) fn clear_pending(&self) {
        self.0.lock().unwrap().pending.clear();
    }

    pub(super) fn drain(&self) -> Vec<IconData> {
        std::mem::take(&mut self.0.lock().unwrap().ready)
    }

    pub(super) fn replace(
        &self,
        tasks: Vec<Task>,
        load: impl Fn(Task) -> Option<IconData> + Send + 'static,
    ) {
        let mut state = self.0.lock().unwrap();
        state.pending.clear();
        for task in tasks {
            if state.active.as_ref() != Some(&task.0)
                && !state.ready.iter().any(|entry| entry.0 == task.0)
                && !state.pending.iter().any(|entry| entry.0 == task.0)
            {
                state.pending.push_back(task);
            }
        }
        if state.active.is_some() {
            return;
        }
        let Some(mut task) = state.pending.pop_front() else {
            return;
        };
        state.active = Some(task.0.clone());
        drop(state);
        let shared = self.0.clone();
        std::thread::spawn(move || {
            loop {
                // Neither network access nor decoding holds the UI's lock.
                let result = load(task);
                let mut state = shared.lock().unwrap();
                if let Some(icon) = result {
                    state.ready.push(icon);
                }
                let Some(next) = state.pending.pop_front() else {
                    state.active = None;
                    return;
                };
                state.active = Some(next.0.clone());
                task = next;
            }
        });
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        self.clear_pending();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    fn task(id: &str) -> Task {
        (id.to_owned(), String::new(), None, Kind::Mod)
    }

    #[test]
    fn eight_cached_views_fetch_twelve_icons_once() {
        let q = Queue::default();
        let tasks = || (0..12).map(|id| task(&id.to_string())).collect();
        let (tx, rx) = mpsc::channel();
        let (go, wait) = mpsc::channel();
        q.replace(tasks(), move |(id, ..)| {
            tx.send(id.clone()).unwrap();
            if id == "0" {
                wait.recv_timeout(Duration::from_secs(3)).unwrap();
            }
            Some((id, 1, 1, vec![255; 4], None))
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), "0");
        for _ in 1..8 {
            q.replace(tasks(), |_| panic!("duplicate worker"));
        }
        go.send(()).unwrap();
        for id in 1..12 {
            assert_eq!(
                rx.recv_timeout(Duration::from_secs(3)).unwrap(),
                id.to_string()
            );
        }
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(3)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert_eq!(q.drain().len(), 12);
    }

    #[test]
    fn failed_icon_does_not_block_retry() {
        let q = Queue::default();
        for ok in [false, true] {
            let (tx, rx) = mpsc::channel();
            q.replace(vec![task("icon")], move |(id, ..)| {
                tx.send(()).unwrap();
                ok.then_some((id, 1, 1, vec![255; 4], None))
            });
            rx.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(
                rx.recv_timeout(Duration::from_secs(3)),
                Err(mpsc::RecvTimeoutError::Disconnected)
            );
            assert_eq!(q.drain().len(), usize::from(ok));
        }
    }

    #[test]
    fn only_active_and_latest_visible_icons_run() {
        let q = Queue::default();
        let (tx, rx) = mpsc::channel();
        let (go, wait) = mpsc::channel();
        q.replace(vec![task("first"), task("obsolete")], move |(id, ..)| {
            tx.send(id.clone()).unwrap();
            wait.recv_timeout(Duration::from_secs(3)).unwrap();
            Some((id, 1, 1, vec![255; 4], None))
        });
        let recv = || rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(recv(), "first");
        for _ in 0..8 {
            q.replace(vec![task("first"), task("new"), task("new")], |_| {
                panic!("duplicate worker")
            });
        }
        go.send(()).unwrap();
        assert_eq!(recv(), "new");
        q.replace(vec![task("first"), task("new"), task("third")], |_| {
            panic!("duplicate worker")
        });
        q.clear_pending();
        go.send(()).unwrap();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(3)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        let ids = q.drain().into_iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(ids, ["first", "new"]);
        assert!(q.drain().is_empty());
    }
}
