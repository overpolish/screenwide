// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! Whether the computer runs on mains power or on its battery, for work worth
//! doing ahead only while power is plentiful, such as keeping the editor's
//! graphics ready. A computer with no battery, or whose source cannot be
//! read, counts as on mains.

use std::time::Duration;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod unsupported;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use unsupported as platform;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;

/// How often [`watch`] reads the source, so a change is acted on within it.
/// Both systems announce a change, but only to a run loop or a window set up
/// to receive it, and a read this often costs nothing measurable.
const POLL: Duration = Duration::from_secs(5);

/// Whether the computer is on mains power now.
pub fn on_mains() -> bool {
  platform::on_mains()
}

/// Calls `changed` with whether the computer is on mains power, once now and
/// again each time that changes, from a thread of its own for as long as the
/// app runs.
pub fn watch(changed: impl Fn(bool) + Send + 'static) {
  let _ = std::thread::Builder::new()
    .name("screenwide-power".to_owned())
    .spawn(move || {
      let mut last = None;
      loop {
        let mains = on_mains();
        if last != Some(mains) {
          last = Some(mains);
          changed(mains);
        }
        std::thread::sleep(POLL);
      }
    });
}
