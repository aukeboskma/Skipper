//! Work on many files or displays at once, so that more than one core is used.

use super::git::Failure;
use futures_util::stream::{self, StreamExt};
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};

/// How many at the same time. The operator screens of this server need a core as well.
pub fn width() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    cores.saturating_sub(1).clamp(1, 8)
}

/// Heavy work away from the threads that answer requests.
pub async fn compute<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Failure> {
    let done = tokio::task::spawn_blocking(work).await;
    done.map_err(|e| Failure::new("internal", e))
}

/// Do all `work`, a few at a time. After a failure nothing new is started, but what is running
/// is finished: a save that is cut off halfway would be missing from the audit trail.
pub async fn each<F: Future<Output = Result<(), Failure>>>(work: Vec<F>) -> Result<(), Failure> {
    let stop = AtomicBool::new(false);
    let one = |f: F| async {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let r = f.await;
        if r.is_err() {
            stop.store(true, Ordering::Relaxed);
        }
        r
    };
    let done: Vec<_> = stream::iter(work)
        .map(one)
        .buffer_unordered(width())
        .collect()
        .await;
    done.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[tokio::test]
    async fn a_failure_stops_what_did_not_start() {
        let (started, finished) = (Mutex::new(0), Mutex::new(0));
        let (s, f) = (&started, &finished);
        let work = (0..1000).map(|i| async move {
            *s.lock().expect("lock") += 1;
            tokio::task::yield_now().await;
            *f.lock().expect("lock") += 1;
            match i {
                0 => Err(Failure::new("save", "no")),
                _ => Ok(()),
            }
        });
        let r = each(work.collect()).await;
        assert_eq!(r.expect_err("fails").code, "save");
        let (started, finished) = (
            *started.lock().expect("lock"),
            *finished.lock().expect("lock"),
        );
        assert_eq!(started, finished);
        assert!(started < 1000);
    }
}
