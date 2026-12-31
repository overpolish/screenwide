// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! What happens each time a tap is found off.

use std::cell::Cell;
use std::sync::OnceLock;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cause {
  /// The callback kept input waiting too long.
  Timeout,
  /// The system says input turned it off.
  UserInput,
  /// Found off before the system said so. Its word on a timeout can come
  /// more than a second late, so with a long `slowest` this is one too.
  Unreported,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Interruption {
  pub tap: &'static str,
  pub cause: Cause,
  /// The longest the callback has taken since the last report.
  pub slowest: Duration,
  /// Whether the tap is back on. One that is not is tried again, and
  /// reported again once it is.
  pub restored: bool,
}

static REPORTER: OnceLock<fn(Interruption)> = OnceLock::new();

/// Where every tap's interruptions go. `reporter` runs on the tap's thread
/// with input waiting on it, so it must not block.
pub fn report_to(reporter: fn(Interruption)) {
  let _ = REPORTER.set(reporter);
}

pub(crate) fn report(interruption: Interruption) {
  if let Some(reporter) = REPORTER.get() {
    reporter(interruption);
  }
}

/// Follows one tap from being found off to being back on.
#[derive(Default)]
pub(crate) struct Watch {
  off: Cell<bool>,
  slowest: Cell<Duration>,
}

impl Watch {
  pub fn took(&self, duration: Duration) {
    self.slowest.set(self.slowest.get().max(duration));
  }

  /// The tap was found off. `on_interrupted` runs once for each time it goes
  /// off, before `turn_on`, so its owner has let go of what it held by the
  /// time events arrive again. `turn_on` answers whether the tap is on.
  pub fn found_off(
    &self,
    tap: &'static str,
    cause: Cause,
    on_interrupted: impl FnOnce(),
    turn_on: impl FnOnce() -> bool,
    report: impl FnOnce(Interruption),
  ) {
    let first = !self.off.replace(true);
    if first {
      on_interrupted();
    }
    let restored = turn_on();
    self.off.set(!restored);
    if first || restored {
      report(Interruption {
        tap,
        cause,
        slowest: self.slowest.take(),
        restored,
      });
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::cell::RefCell;

  #[test]
  fn the_owner_lets_go_before_the_tap_is_back_on() {
    let watch = Watch::default();
    let order = RefCell::new(Vec::new());
    watch.took(Duration::from_secs(2));
    watch.took(Duration::from_millis(1));
    watch.found_off(
      "test",
      Cause::Timeout,
      || order.borrow_mut().push("let go"),
      || {
        order.borrow_mut().push("on");
        true
      },
      |report| {
        assert_eq!(report.slowest, Duration::from_secs(2));
        assert!(report.restored);
      },
    );
    assert_eq!(order.into_inner(), ["let go", "on"]);
  }

  #[test]
  fn a_tap_that_stays_off_is_retried_without_repeating_itself() {
    let watch = Watch::default();
    let interrupted = Cell::new(0);
    let reports = RefCell::new(Vec::new());
    let found_off = |turns_on: bool| {
      watch.found_off(
        "test",
        Cause::Unreported,
        || interrupted.set(interrupted.get() + 1),
        || turns_on,
        |report| reports.borrow_mut().push(report.restored),
      );
    };
    found_off(false);
    found_off(false);
    found_off(false);
    found_off(true);
    assert_eq!(interrupted.get(), 1);
    assert_eq!(*reports.borrow(), [false, true]);
    // Going off again is a new interruption.
    found_off(true);
    assert_eq!(interrupted.get(), 2);
  }
}
