// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the editor needs in place before any of its windows opens.

use super::*;

pub fn initialize(app: &AppHandle) {
  let state = app.state::<EditorState>();
  *state
    .recording_output
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner()) = load_recording_output(app);
  *state
    .screenshot_output
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner()) = load_screenshot_output(app);
  *state
    .screenshot_background_radius_percent
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner()) = load_screenshot_background_radius(app);
  *state
    .screenshot_radius
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner()) = load_screenshot_radius(app);
  *state
    .cursor_effects
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner()) = load_cursor_effects(app);
  *state
    .keyboard_effects
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner()) = load_keyboard_effects(app);
  *state
    .recording_choices
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner()) = load_recording_choices(app);
  *state
    .screenshot_delete_project_after_export
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner()) =
    load_screenshot_delete_project_after_export(app);
  crate::projects_folder::sweep_cancelled(app);
  super::screenshot_project::temporary::sweep(app);
  // Off the launch path: what has waited 30 days in Recently Deleted goes to
  // the Trash, which can take a moment for a large project, and voice clips
  // kept a week with notes whose speakers were never named are deleted.
  let expiring = app.clone();
  tauri::async_runtime::spawn_blocking(move || {
    screenwide_project::expire(&expiring);
    if let Ok(projects) = crate::projects_folder::projects_directory(&expiring) {
      screenwide_notes::clips::expire(&projects);
    }
  });
  if let Ok(data) = app.path().app_data_dir() {
    screenwide_images::store::initialize(&data);
    screenwide_sound_track::store::initialize(&data);
    // Pictures given images before upscaling was, or while the app was
    // quit part-way through drawing one.
    crate::upscale::prepare_pictures(app);
  }
  #[cfg(target_os = "macos")]
  super::pointer::listen(app);
  keep_ready_on_mains();
}

/// On mains power the editor's graphics device stays open with the canvas
/// pipelines its frames draw with built, from launch or from being plugged
/// in, so an editor opened later draws its first annotation of any kind at
/// once. On battery the device opens with an editor and closes a minute
/// after the last one, as it always has, so a laptop's discrete graphics can
/// switch off.
fn keep_ready_on_mains() {
  screenwide_power::watch(|mains| {
    screenwide_gpu::keep_open(screenwide_gpu::Workload::Heavy, mains);
    if mains {
      if let Err(error) = screenwide_workspace::scene::WorkspaceScene::prepare() {
        eprintln!("The editor's graphics could not be prepared: {error}");
      }
    }
  });
}
