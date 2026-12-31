// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: Elastic-2.0

//! Starting clean after macOS turned the event tap off. Releases may have
//! been missed, so nothing Glide believes is held or under way can be
//! trusted: a glide is cancelled as Escape would, which also gives the
//! pointer back, and a control still held has to be pressed again.

use tauri::AppHandle;

use super::{
  deliberate, native_settings,
  session::{self, SharedState},
  spaces, trackpad,
};

pub(super) fn start_clean(app: &AppHandle, state: &SharedState) {
  native_settings::forget_held();
  deliberate::forget_missed_releases();
  trackpad::forget_episode();
  session::cancel_current(app);
  spaces::cancel(app);
  // After the cancel, which leaves latches of its own for a gesture whose end
  // may already have gone by.
  session::forget_latches(state);
}
