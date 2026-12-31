// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! How long a capture tool takes from its shortcut to its overlay being up,
//! written to the shortcut diagnostics: the wait depends on the machine, its
//! power source and how long the app has been idle, so it can only be judged
//! where it happens.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use crate::app_windows::WindowLabel;
use crate::shortcuts::{diagnostics, ShortcutAction};

/// Past this the tool was turned away or cancelled, and what comes up later
/// was asked for some other way.
const LONGEST: Duration = Duration::from_secs(30);

struct Asked {
  overlay: WindowLabel,
  at: Instant,
  was_built: bool,
}

static ASKED: Mutex<Option<Asked>> = Mutex::new(None);

pub(crate) fn asked(app: &AppHandle, action: ShortcutAction) {
  let overlay = match action {
    ShortcutAction::TakeScreenshot | ShortcutAction::TakeReferenceScreenshot => {
      WindowLabel::RegionSelector
    }
    ShortcutAction::RecognizeText => WindowLabel::TextRecognition,
    ShortcutAction::RulerOverlay => WindowLabel::Ruler,
    _ => return,
  };
  *ASKED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Asked {
    overlay,
    at: Instant::now(),
    was_built: app.get_webview_window(overlay.as_str()).is_some(),
  });
}

/// `overlay` is up and takes input.
pub(crate) fn shown(overlay: WindowLabel) {
  let asked = ASKED
    .lock()
    .unwrap_or_else(PoisonError::into_inner)
    .take_if(|asked| asked.overlay == overlay);
  let Some(asked) = asked.filter(|asked| asked.at.elapsed() < LONGEST) else {
    return;
  };
  diagnostics::record(
    "capture_tool_shown",
    serde_json::json!({
      "overlay": overlay.as_str(), "milliseconds": asked.at.elapsed().as_millis() as u64,
      "overlayWasBuilt": asked.was_built, "onMains": screenwide_power::on_mains(),
    }),
  );
}
