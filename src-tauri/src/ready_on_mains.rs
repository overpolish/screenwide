// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! What is made ready ahead, and kept, while the computer is on mains power.
//! Even from what the build compiled, a pipeline costs the graphics driver
//! seconds to build afresh, so the editor's and the settings previews'
//! devices open from launch or from being plugged in, build what those draw
//! with in the background, and stay open. On battery each opens when first
//! wanted and closes a minute after its last use, as it always has, so a
//! laptop's discrete graphics can switch off.

use screenwide_gpu::Workload;

pub(crate) fn watch() {
  screenwide_power::watch(|mains| {
    for workload in [Workload::Heavy, Workload::Light] {
      screenwide_gpu::keep_open(workload, mains);
    }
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
  });
}
