// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! What is held down, by the hardware's account and by a tap's. The two
//! differ after an interruption, when a release came while the tap was off.

use std::cell::RefCell;

/// `kCGEventSourceStateHIDSystemState`: the hardware's own state, whatever
/// any tap made of the events.
const HARDWARE: i32 = 1;

extern "C" {
  fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
  fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
}

/// Whether the key with this virtual key code is down. One a tap keeps from
/// the system can read as up while it is held.
pub fn key_is_down(code: u16) -> bool {
  // SAFETY: reads system state by value.
  unsafe { CGEventSourceKeyState(HARDWARE, code) }
}

/// Whether a mouse button is down: 0 left, 1 right, 2 middle, then the rest.
pub fn button_is_down(button: u32) -> bool {
  // SAFETY: reads system state by value.
  unsafe { CGEventSourceButtonState(HARDWARE, button) }
}

/// The keys or buttons a tap has seen go down and not yet come up.
pub struct Held<T>(RefCell<Vec<T>>);

impl<T> Default for Held<T> {
  fn default() -> Self {
    Self(RefCell::new(Vec::new()))
  }
}

impl<T: Copy + PartialEq> Held<T> {
  pub fn note(&self, item: T, down: bool) {
    let mut held = self.0.borrow_mut();
    held.retain(|each| *each != item);
    if down {
      held.push(item);
    }
  }

  /// Takes out what is no longer down: the releases the tap missed.
  pub fn take_released(&self, is_down: impl Fn(T) -> bool) -> Vec<T> {
    let mut held = self.0.borrow_mut();
    let (still, released) = held.iter().copied().partition(|item| is_down(*item));
    *held = still;
    released
  }
}

#[cfg(test)]
mod tests {
  use super::Held;

  #[test]
  fn only_the_releases_that_were_missed_are_taken_and_only_once() {
    let held = Held::default();
    for key in [1, 2, 3] {
      held.note(key, true);
    }
    held.note(3, true);
    held.note(1, false);
    assert_eq!(held.take_released(|key| key == 2), [3]);
    assert!(held.take_released(|key| key == 2).is_empty());
    assert_eq!(held.take_released(|_| false), [2]);
  }
}
