// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! What is made ready ahead of being wanted, and kept. Even from what the
//! build compiled, a pipeline costs the graphics driver seconds to build
//! afresh, and a webview takes as long to start on a laptop saving power.
//!
//! The capture tools (Quick Screenshot, the Ruler, Text Recognition) are
//! always kept, on battery too: they are wanted the moment their shortcut is
//! pressed. Their overlays are built hidden at launch, and the light device
//! they draw on stays open. Hidden they draw nothing, so what they cost is
//! memory, and the light device is on the graphics processor that draws the
//! screen and so is on anyway.
//!
//! The editor's device and the settings previews' pipelines are made ready
//! only on mains power. On battery the editor's device closes once unused, so
//! a laptop's discrete graphics can switch off.

use std::sync::atomic::{AtomicBool, Ordering};

use screenwide_gpu::Workload;
use tauri::AppHandle;

use crate::app_windows::{on_demand, WindowLabel};

static ON_MAINS: AtomicBool = AtomicBool::new(false);

pub(crate) fn watch(app: &AppHandle) {
  screenwide_gpu::keep_open(Workload::Light, true);
  #[cfg(any(target_os = "macos", target_os = "windows"))]
  {
    // The device can only move to another graphics processor once the hidden
    // overlays have let go of their surfaces on it.
    screenwide_gpu::on_idle(
      Workload::Light,
      crate::app_windows::screenshot_region::region_osc::release_hidden,
    );
    screenwide_gpu::on_move(prepare_light);
  }
  reconcile_capture_tools(app);
  screenwide_power::watch(move |mains| {
    ON_MAINS.store(mains, Ordering::Relaxed);
    screenwide_gpu::keep_open(Workload::Heavy, mains);
    on_demand::keep_unused(mains);
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    prepare_light();
    if !mains {
      return;
    }
    if let Err(error) = screenwide_workspace::scene::WorkspaceScene::prepare() {
      eprintln!("The editor's graphics could not be prepared: {error}");
    }
  });
}

/// Opens the light device and builds what is drawn with on it.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn prepare_light() {
  if let Err(error) = crate::app_windows::screenshot_region::region_osc::prepare() {
    eprintln!("The capture tools' graphics could not be prepared: {error}");
  }
  if !ON_MAINS.load(Ordering::Relaxed) {
    return;
  }
  if let Err(error) = screenwide_settings_preview::Preview::prepare() {
    eprintln!("The settings previews' graphics could not be prepared: {error}");
  }
}

/// Has the overlay of each capture tool that may be used built, hidden, and
/// lets go of one that may not: at launch, and whenever a tool is switched on
/// or off or its licence changes.
pub(crate) fn reconcile_capture_tools(app: &AppHandle) {
  on_demand::prepare(app, WindowLabel::RegionSelector);
  keep(
    app,
    WindowLabel::TextRecognition,
    crate::text_recognition::settings::enabled(),
    crate::text_recognition::is_active,
  );
  keep(
    app,
    WindowLabel::Ruler,
    crate::ruler::settings::enabled()
      && crate::licensing::allows(app, crate::licensing::Tool::Ruler),
    crate::ruler::is_active,
  );
}

fn keep(app: &AppHandle, label: WindowLabel, wanted: bool, in_use: fn(&AppHandle) -> bool) {
  if wanted {
    on_demand::prepare(app, label);
  } else if !in_use(app) {
    on_demand::close(app, label);
  }
}
