//! Each launcher worker sends a single result. Treat a closed channel as
//! terminal as well: otherwise the progress overlay can never be dismissed.
use std::sync::mpsc::{Receiver, TryRecvError};

pub(super) fn take<T>(slot: &mut Option<Receiver<Result<T, String>>>) -> Option<Result<T, String>> {
    let result = match slot.as_ref()?.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => Err("Background task stopped. Please retry.".into()),
    };
    *slot = None;
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn disconnection_finishes_once_and_the_retry_can_succeed() {
        let (tx, rx) = channel();
        let mut worker = Some(rx);
        assert!(take(&mut worker).is_none());
        assert!(worker.is_some());
        drop(tx);
        assert!(take(&mut worker).unwrap().is_err());
        assert!(worker.is_none());
        assert!(take(&mut worker).is_none());

        let (tx, rx) = channel();
        worker = Some(rx);
        tx.send(Ok(7)).unwrap();
        drop(tx);
        assert_eq!(take(&mut worker), Some(Ok(7)));
        assert!(take(&mut worker).is_none());
    }

    #[test]
    fn actual_error_is_delivered_even_if_the_sender_is_still_alive() {
        let (tx, rx) = channel::<Result<(), String>>();
        let mut worker = Some(rx);
        tx.send(Err("disk full".into())).unwrap();
        assert_eq!(take(&mut worker), Some(Err("disk full".into())));
        assert!(worker.is_none());
    }
}
