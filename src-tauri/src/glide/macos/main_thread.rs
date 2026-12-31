// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: Elastic-2.0

//! Reads that only the main thread can answer. The event tap's thread holds
//! up every key and click in the system while it waits, and macOS turns the
//! tap off if that goes on too long, so there the wait has a limit and the
//! gesture goes without.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use objc2::MainThreadMarker;
use tauri::AppHandle;

/// Opening a glide asks up to four times, which together have to stay under
/// the second or so macOS allows a tap.
const LIMIT: Duration = Duration::from_millis(150);
/// How long a main thread that missed the limit is not asked again. Without
/// it each event of a scroll would wait out the limit in turn.
const BACK_OFF: Duration = Duration::from_secs(1);

thread_local! {
  static LIMITED: Cell<bool> = const { Cell::new(false) };
  static MISSED: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Gives every read made from this thread the limit.
pub(super) fn limit_this_thread() {
  LIMITED.set(true);
}

/// Runs `read` on the main thread and answers with its result; a caller
/// already there runs it directly. `None` means it did not run at all.
pub(in crate::glide) fn read<T: Send + 'static>(
  app: &AppHandle,
  read: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
  if MainThreadMarker::new().is_some() {
    return Some(read());
  }
  let limited = LIMITED.get();
  if limited && MISSED.get().is_some_and(|at| at.elapsed() < BACK_OFF) {
    return None;
  }
  let answer = ask(
    |job| app.run_on_main_thread(job).is_ok(),
    limited.then_some(LIMIT),
    read,
  );
  if limited {
    MISSED.set(answer.is_none().then(Instant::now));
  }
  answer
}

/// Posts `read` and waits for its answer, up to `limit`. A read given up on
/// never runs, so one that presents something cannot do so after its caller
/// has moved on; one already under way at the limit is waited for.
fn ask<T: Send + 'static>(
  post: impl FnOnce(Box<dyn FnOnce() + Send>) -> bool,
  limit: Option<Duration>,
  read: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
  let claimed = Arc::new(AtomicBool::new(false));
  let claim = Arc::clone(&claimed);
  let (answer, answered) = mpsc::sync_channel(1);
  let posted = post(Box::new(move || {
    if !claim.swap(true, Ordering::AcqRel) {
      let _ = answer.send(read());
    }
  }));
  if !posted {
    return None;
  }
  let Some(limit) = limit else {
    return answered.recv().ok();
  };
  match answered.recv_timeout(limit) {
    Ok(value) => Some(value),
    Err(_) if claimed.swap(true, Ordering::AcqRel) => answered.recv().ok(),
    Err(_) => None,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const SHORT: Option<Duration> = Some(Duration::from_millis(20));

  #[test]
  fn a_read_given_up_on_never_runs() {
    let ran = Arc::new(AtomicBool::new(false));
    let runs = Arc::clone(&ran);
    let mut queued = None;
    let answer = ask(
      |job| {
        queued = Some(job);
        true
      },
      SHORT,
      move || runs.store(true, Ordering::Release),
    );
    assert!(answer.is_none());
    queued.unwrap()();
    assert!(!ran.load(Ordering::Acquire));
  }

  #[test]
  fn a_read_under_way_at_the_limit_is_waited_for() {
    let (began, has_begun) = mpsc::channel();
    let answer = ask(
      |job| {
        std::thread::spawn(job);
        has_begun.recv().is_ok()
      },
      SHORT,
      move || {
        began.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(120));
        7
      },
    );
    assert_eq!(answer, Some(7));
  }
}
