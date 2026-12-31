// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! Event taps that stay on. macOS turns a tap off when its callback keeps
//! input waiting too long, and leaves it off: the thread runs on, nothing
//! fails, and no event ever arrives again. Every tap in Screenwide is run by
//! [`Tap::run`], which turns it back on, tells its owner that events were
//! missed, and reports why.

#![cfg(target_os = "macos")]

mod held;
mod tap;
mod watch;

pub use held::{button_is_down, key_is_down, Held};
pub use tap::{Running, Tap};
pub use watch::{report_to, Cause, Interruption};
