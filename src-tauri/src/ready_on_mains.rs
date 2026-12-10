// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! What is made ready ahead, and kept, while the computer is on mains power.
//! Even from what the build compiled, a pipeline costs the graphics driver
//! seconds to build afresh, and a webview takes as long to start on a laptop
//! saving power, so from launch or from being plugged in the editor's and
//! the settings previews' devices open and build what those draw with, the
//! capture tools' overlays are built hidden, and all of it stays. On battery
//! each opens or is built when first wanted and goes once it has gone unused
//! for a while, as it always has, so a laptop's discrete graphics can switch
//! off and the memory comes back.

use screenwide_gpu::Workload;
use tauri::AppHandle;

use crate::app_windows::{on_demand, WindowLabel};

pub(crate) fn watch(app: &AppHandle) {
  let app = app.clone();
  screenwide_power::watch(move |mains| {
    for workload in [Workload::Heavy, Workload::Light] {
      screenwide_gpu::keep_open(workload, mains);
    }
    on_demand::keep_unused(mains);
    if !mains {
      return;
    }
    if let Err(error) = screenwide_workspace::scene::WorkspaceScene::prepare() {
      eprintln!("The editor's graphics could not be prepared: {error}");
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    if let Err(error) = screenwide_settings_preview::Preview::prepare() {
      eprintln!("The settings previews' graphics could not be prepared: {error}");
    }
    prepare_capture_overlays(&app);
  });
}

/// Builds, hidden, the overlays of the capture tools that may be used, so
/// even the first use after launch takes an area at once.
fn prepare_capture_overlays(app: &AppHandle) {
  on_demand::prepare(app, WindowLabel::RegionSelector);
  if crate::text_recognition::settings::enabled() {
    on_demand::prepare(app, WindowLabel::TextRecognition);
  }
  if crate::ruler::settings::enabled()
    && crate::licensing::allows(app, crate::licensing::Tool::Ruler)
  {
    on_demand::prepare(app, WindowLabel::Ruler);
  }
}
