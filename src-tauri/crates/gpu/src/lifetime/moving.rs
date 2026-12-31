// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! Moving the light device back to the integrated graphics processor. Opened
//! while a laptop is docked with its lid shut, it is on the discrete one,
//! which draws the only screens. Kept open there after undocking, it would
//! keep that processor from switching off for as long as the app runs, so
//! once the integrated one draws a screen again the device closes and opens
//! on that instead.

use std::sync::OnceLock;

use super::super::{adapters, Gpu};

static ON_MOVE: OnceLock<fn()> = OnceLock::new();

/// Has `prepare` called once the light device has closed to move, to open it
/// again and build what is drawn with on it.
pub fn on_move(prepare: fn()) {
  let _ = ON_MOVE.set(prepare);
}

/// Whether light work on `gpu` belongs on an integrated graphics processor
/// instead.
pub(super) fn is_due(gpu: &Gpu) -> bool {
  let usable: Vec<i64> = gpu
    .integrated_elsewhere
    .iter()
    .copied()
    .filter(|&adapter| !adapters::has_refused(adapter))
    .collect();
  !usable.is_empty() && adapters::any_drives_a_display(&usable)
}

pub(super) fn moved() {
  if let Some(prepare) = ON_MOVE.get() {
    prepare();
  }
}
