// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: Elastic-2.0

//! Screenwide's own windows, resolved without the Accessibility API. Asking
//! that API about our own process makes the tap thread interrogate our own busy
//! run loop through WebKit's remote proxies, which answers with husks - no
//! role, no subrole - so hit-testing and writing both go native here. Tauri
//! knows exactly where its windows are, how tall their chrome is and how to
//! move them, none of which needs guessing.
//!
//! Which of our windows may be carried is decided by name, not by asking macOS
//! what kind of window it is: every overlay Screenwide puts on screen - the
//! Glide preview above all - is excluded by construction rather than by a
//! classification that could go the wrong way.

use cidre::cg;
use core_graphics::geometry::CGPoint;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSWindow};
use objc2_foundation::{NSPoint, NSRect};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, WebviewWindow};

use super::main_thread;
use super::titlebar::{ax_titlebar_at, AxTitlebar, CHROME_MARGIN, FALLBACK_TITLEBAR_HEIGHT};

/// Whether a point is on any titlebar a gesture may act on - a foreign one, or
/// one of our own. The Accessibility hit test goes first because it is the one
/// probe already paid for on every sample; the native resolver's main-thread
/// hops are spent only when the hit says the point is over Screenwide itself.
pub(super) fn any_titlebar(app: &AppHandle, point: CGPoint) -> bool {
  match ax_titlebar_at(point) {
    AxTitlebar::Titlebar(..) => true,
    AxTitlebar::OwnProcess => is_own_titlebar(app, point),
    AxTitlebar::Miss => false,
  }
}

/// The allowlisted window of ours whose titlebar a global point lands on, with
/// its logical outer frame - the same rectangle, in the same space, that the
/// Accessibility path reports for a foreign window. A window of ours standing
/// over that titlebar there, such as the teleprompter, hides it, as any window
/// in front hides a foreign one from the Accessibility hit test.
///
/// Everything is read in one visit to the main thread, where Tauri answers for
/// its windows directly; from here each question would be a wait of its own.
pub(super) fn own_window_at(app: &AppHandle, point: CGPoint) -> Option<(WebviewWindow, cg::Rect)> {
  let windows = app.clone();
  main_thread::read(app, move || {
    crate::glide::GLIDABLE_WINDOW_LABELS
      .iter()
      .find_map(|label| {
        let window = windows.get_webview_window(label.as_str())?;
        let frame = window_hit(&window, point)?;
        is_front_at(&window, point).then_some((window, frame))
      })
  })
  .flatten()
}

/// Whether a point is on the titlebar of one of our own windows. The tap-side
/// callers only need the verdict, and phrasing it this way keeps the own path
/// beside the Accessibility `is_titlebar` it stands next to.
pub(super) fn is_own_titlebar(app: &AppHandle, point: CGPoint) -> bool {
  own_window_at(app, point).is_some()
}

/// A window's logical outer frame: where it is and how big it is, decorations
/// included, in the top-left-origin space Accessibility geometry also uses.
pub(super) fn logical_frame(window: &WebviewWindow) -> Option<cg::Rect> {
  read_window(window, |window| {
    let scale = window.scale_factor().ok()?;
    let position: LogicalPosition<f64> = window.outer_position().ok()?.to_logical(scale);
    let size: LogicalSize<f64> = window.outer_size().ok()?.to_logical(scale);
    Some(cg::Rect {
      origin: cg::Point {
        x: position.x,
        y: position.y,
      },
      size: cg::Size {
        width: size.width,
        height: size.height,
      },
    })
  })
}

/// How much larger the window is than the page inside it. Tauri sizes windows
/// by their inner extent, so a caller placing an outer rectangle takes this off
/// first; a window with no native decorations reports zero, which is the truth.
pub(super) fn decoration_size(window: &WebviewWindow) -> Option<LogicalSize<f64>> {
  let scale = window.scale_factor().ok()?;
  let outer: LogicalSize<f64> = window.outer_size().ok()?.to_logical(scale);
  let inner: LogicalSize<f64> = window.inner_size().ok()?.to_logical(scale);
  Some(LogicalSize::new(
    outer.width - inner.width,
    outer.height - inner.height,
  ))
}

/// The smallest outer size the window accepts, in logical points. AppKit holds
/// a user's drag to this but not a programmatic resize, which is what Tauri's
/// `set_size` is, so a placement has to ask before sizing the window. Tao
/// stores the configured minimum as the frame `minSize`; a content minimum is
/// converted to a frame and honoured too, whichever is the larger.
pub(super) fn min_outer_size(window: &WebviewWindow) -> Option<(f64, f64)> {
  read_window(window, |window| {
    let raw = window.ns_window().ok()?;
    let native: &NSWindow = unsafe { &*raw.cast() };
    let frame = native.minSize();
    let content = native
      .frameRectForContentRect(NSRect::new(NSPoint::ZERO, native.contentMinSize()))
      .size;
    Some((
      frame.width.max(content.width),
      frame.height.max(content.height),
    ))
  })
}

/// Whether the window may be resized.
pub(super) fn is_resizable(window: &WebviewWindow) -> bool {
  read_window(window, |window| window.is_resizable().ok()).unwrap_or(false)
}

/// Whether a press at `point` would land on `window`: no other window of
/// ours, such as the teleprompter, stands over it there. AppKit's hit test
/// passes through windows that ignore the mouse, as a press does.
/// Main thread only.
fn is_front_at(window: &WebviewWindow, point: CGPoint) -> bool {
  let Some(mtm) = MainThreadMarker::new() else {
    return false;
  };
  let (Ok(raw), Some(primary)) = (window.ns_window(), NSScreen::screens(mtm).firstObject()) else {
    return false;
  };
  let native: &NSWindow = unsafe { &*raw.cast() };
  // AppKit measures the desktop up from the primary display's bottom edge;
  // the point, down from its top edge.
  let at = NSPoint::new(point.x, primary.frame().size.height - point.y);
  let front = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(at, 0, mtm);
  front == native.windowNumber()
}

/// Reads one of our windows on the main thread, in one visit however much is
/// asked of it.
fn read_window<T: Send + 'static>(
  window: &WebviewWindow,
  read: impl FnOnce(&WebviewWindow) -> Option<T> + Send + 'static,
) -> Option<T> {
  let target = window.clone();
  main_thread::read(window.app_handle(), move || read(&target)).flatten()
}

/// The frame of a window the point lands on the titlebar of. A hidden or
/// minimized window is nowhere, whatever its last frame said.
fn window_hit(window: &WebviewWindow, point: CGPoint) -> Option<cg::Rect> {
  if !window.is_visible().ok()? || window.is_minimized().ok()? {
    return None;
  }
  let frame = logical_frame(window)?;
  let bottom = chrome_bottom(window, frame)?;
  let hit = point.x >= frame.origin.x
    && point.x <= frame.origin.x + frame.size.width
    && point.y >= frame.origin.y
    && point.y <= bottom;
  hit.then_some(frame)
}

/// The lowest point that still starts a gesture. Tauri measures the real
/// decoration height for us - outer frame against inner frame, no heuristic -
/// but a window that draws its own titlebar in the page has decorations turned
/// off, so that measurement is zero and says nothing about the band the user
/// sees. Those fall back to the same height the Accessibility path uses for the
/// custom titlebars it cannot measure either.
fn chrome_bottom(window: &WebviewWindow, frame: cg::Rect) -> Option<f64> {
  let scale = window.scale_factor().ok()?;
  let inner: LogicalPosition<f64> = window.inner_position().ok()?.to_logical(scale);
  let native = inner.y - frame.origin.y;
  let chrome = if native > 0.0 {
    native
  } else {
    FALLBACK_TITLEBAR_HEIGHT
  };
  Some((frame.origin.y + chrome + CHROME_MARGIN).min(frame.origin.y + frame.size.height))
}
