// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::{AppHandle, Emitter};

use crate::app_windows::WindowLabel;

/// Sits above every recording panel's native macOS level: the island, its
/// window list and the pop-ups (28 to 31).
pub const FOREGROUND_LEVEL: isize = 33;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureOverlay {
  Annotate,
  Ruler,
  TextRecognition,
}

/// Gives capture overlays a stable order above the recording controls on
/// macOS. Windows has no window levels: an overlay is kept always on top,
/// and one given a level below the foreground, as for a screenshot taken
/// through it, goes under the screenshot's overlay instead.
pub fn set_level(window: &tauri::WebviewWindow, level: isize) -> Result<(), String> {
  #[cfg(target_os = "windows")]
  {
    // Reapplying always on top brings the window to the front of the band,
    // so stepping back has to come after it.
    crate::app_windows::initialize_capture_overlay(window).map_err(|error| error.to_string())?;
    if level < FOREGROUND_LEVEL {
      crate::app_windows::place_under_region_selector(window).map_err(|error| error.to_string())?;
    }
    Ok(())
  }

  #[cfg(target_os = "macos")]
  {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let window = window.clone();
    let app = window.app_handle().clone();
    app
      .run_on_main_thread(move || {
        let result = window
          .ns_window()
          .map_err(|error| error.to_string())
          .map(|raw_window| {
            let native_window: &objc2_app_kit::NSWindow = unsafe { &*raw_window.cast() };
            native_window.setLevel(level);
            crate::app_windows::panel_presentation_macos::disable_order_animation(native_window);
          });
        let _ = sender.send(result);
      })
      .map_err(|error| error.to_string())?;
    receiver.recv().map_err(|error| error.to_string())?
  }

  #[cfg(not(any(target_os = "macos", target_os = "windows")))]
  {
    let _ = (window, level);
    Ok(())
  }
}

/// Extension point for capture tools that must be mutually exclusive while
/// still allowing overlays to survive a handoff: a screenshot keeps the ruler
/// in the shot and the live annotations as an editable layer.
pub fn dismiss_except(app: &AppHandle, preserved: &[CaptureOverlay]) {
  if !preserved.contains(&CaptureOverlay::Annotate) {
    crate::annotate::dismiss(app);
  }
  if !preserved.contains(&CaptureOverlay::TextRecognition) {
    crate::text_recognition::dismiss(app);
  }
  if !preserved.contains(&CaptureOverlay::Ruler) {
    crate::ruler::dismiss(app);
  }
}

pub fn dismiss_all(app: &AppHandle) {
  dismiss_except(app, &[]);
}

/// Whether a frozen-desktop tool currently owns input. Glide's global input
/// monitors remain installed for the life of the app, so they must consult
/// this shared boundary before starting any gesture of their own.
pub fn blocks_glide(app: &AppHandle) -> bool {
  crate::annotate::is_active(app)
    || crate::ruler::is_active(app)
    || crate::text_recognition::is_active(app)
}

pub fn emit_lifecycle(app: &AppHandle, active: bool) {
  let event = if active {
    "capture-overlay://started"
  } else {
    "capture-overlay://ended"
  };
  let _ = app.emit_to(WindowLabel::Island.as_str(), event, ());
}

// xcap::Monitor wraps a raw display handle that is not Send on every
// platform, so the command future may never hold one across an await.
// Enumerating synchronously drops the handles before the first snapshot.
pub fn monitor_layout(app: &AppHandle) -> Result<Vec<(u32, f64, tauri::Monitor)>, String> {
  let capture_monitors = xcap::Monitor::all().map_err(|error| error.to_string())?;
  let tauri_monitors = app
    .available_monitors()
    .map_err(|error| error.to_string())?;
  if capture_monitors.len() != tauri_monitors.len() {
    return Err("Tauri and xcap returned different monitor counts".to_owned());
  }

  capture_monitors
    .into_iter()
    .zip(tauri_monitors)
    .map(|(capture_monitor, monitor)| {
      let monitor_id = capture_monitor.id().map_err(|error| error.to_string())?;
      Ok((monitor_id, monitor.scale_factor(), monitor))
    })
    .collect()
}

/// The window `label`'s native overlay is hosted in, built first if it is
/// not, laid over `monitor`. It is kept hidden between sessions, so a session
/// started on another monitor moves it there.
pub async fn host_over(
  app: &AppHandle,
  label: WindowLabel,
  monitor: &tauri::Monitor,
) -> Result<tauri::WebviewWindow, String> {
  let window = crate::app_windows::on_demand::opened(app, label).await?;
  window
    .set_size(*monitor.size())
    .and_then(|()| window.set_position(*monitor.position()))
    .and_then(|()| window.set_ignore_cursor_events(false))
    .map_err(|error| error.to_string())?;
  set_level(&window, FOREGROUND_LEVEL)?;
  Ok(window)
}

/// Hides an overlay host kept for its next session ([`host_over`]). The
/// session made it the app's main and key window, which macOS orders back to
/// the front when the app is next activated, where, transparent and over
/// every display, it would take every click unseen: it gives both up first,
/// and lets clicks through until a session shows it again.
pub fn put_host_away(window: &tauri::WebviewWindow) {
  #[cfg(target_os = "macos")]
  crate::osc::cursor_macos::prepare_window_close(window);
  let _ = window.set_ignore_cursor_events(true);
  let _ = crate::app_windows::hide(window);
}
