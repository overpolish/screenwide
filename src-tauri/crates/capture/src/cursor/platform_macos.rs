// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

mod events;
/// Which window a press lands on.
mod own_window;
/// What a cursor no stock image matches is, read from its shape.
mod picture;
use events::current_event;
use events::is_motion;
use events::number;
use events::raw_event;
pub(super) use own_window::on_own_window;

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::Hasher;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use core_graphics::event::{CGEvent, CGEventTapOptions, CGEventType, CallbackResult, EventField};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use objc2_app_kit::NSCursor;
use screenwide_event_tap::{button_is_down, Held, Tap};

use super::front_app::FrontApp;
use super::CursorPicture;
use super::{
  ButtonState, CursorAppearance, CursorButton, CursorStyle, EventSink, RawCursorEvent,
  RawCursorEventKind,
};

const CACHE_LIMIT: usize = 256;
const RUN_LOOP_POLL: Duration = Duration::from_millis(50);
const START_TIMEOUT: Duration = Duration::from_secs(2);
const MOVEMENT_INTERVAL: Duration = Duration::from_micros(7_500);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct CursorFingerprint {
  bytes: usize,
  hash: u64,
  height: u64,
  hotspot_x: u64,
  hotspot_y: u64,
  width: u64,
}

fn fingerprint(cursor: &NSCursor) -> CursorFingerprint {
  let hotspot = cursor.hotSpot();
  let image = cursor.image();
  let size = image.size();
  let data = image.TIFFRepresentation();
  let mut hasher = DefaultHasher::new();
  if let Some(data) = &data {
    // These bytes are hashed and dropped; only the hash is kept, to map
    // AppKit's cursor to what it is. A custom cursor's picture is read again
    // from the cursor, once, to be kept beside the sidecar (`picture`).
    // SAFETY: `data` is immutable and retained for the lifetime of this slice.
    hasher.write(unsafe { data.as_bytes_unchecked() });
  }
  CursorFingerprint {
    bytes: data.as_ref().map_or(0, |data| data.len()),
    hash: hasher.finish(),
    height: size.height.to_bits(),
    hotspot_x: hotspot.x.to_bits(),
    hotspot_y: hotspot.y.to_bits(),
    width: size.width.to_bits(),
  }
}

struct CursorCatalog {
  // Keyed by image content, not by `NSImage` pointer identity: on macOS 26
  // `currentSystemCursor().image()` hands back a fresh `NSImage` every call, so
  // a pointer key never hit the cache and every poll retained another copy of
  // the image's reps (measured ~2.5GB of live CGImage/NSBitmapImageRep over a
  // seven minute recording). Only the resolved style, and a custom cursor's
  // picture, are cached; the size and hotspot are cheap to read fresh from
  // the cursor each call.
  cache: RefCell<HashMap<CursorFingerprint, (CursorStyle, Option<CursorPicture>)>>,
  entries: Vec<(CursorStyle, CursorFingerprint)>,
}

impl CursorCatalog {
  #[allow(deprecated)]
  fn new() -> Self {
    let cursors = vec![
      (CursorStyle::Arrow, NSCursor::arrowCursor()),
      (CursorStyle::IBeam, NSCursor::IBeamCursor()),
      (
        CursorStyle::VerticalIBeam,
        NSCursor::IBeamCursorForVerticalLayout(),
      ),
      (CursorStyle::Crosshair, NSCursor::crosshairCursor()),
      (CursorStyle::PointingHand, NSCursor::pointingHandCursor()),
      (CursorStyle::OpenHand, NSCursor::openHandCursor()),
      (CursorStyle::ClosedHand, NSCursor::closedHandCursor()),
      (
        CursorStyle::ResizeHorizontal,
        NSCursor::resizeLeftRightCursor(),
      ),
      (CursorStyle::ResizeVertical, NSCursor::resizeUpDownCursor()),
      (CursorStyle::ContextMenu, NSCursor::contextualMenuCursor()),
      (CursorStyle::DragCopy, NSCursor::dragCopyCursor()),
      (CursorStyle::DragLink, NSCursor::dragLinkCursor()),
      (
        CursorStyle::DisappearingItem,
        NSCursor::disappearingItemCursor(),
      ),
      (
        CursorStyle::NotAllowed,
        NSCursor::operationNotAllowedCursor(),
      ),
      (CursorStyle::ZoomIn, NSCursor::zoomInCursor()),
      (CursorStyle::ZoomOut, NSCursor::zoomOutCursor()),
    ];
    Self {
      cache: RefCell::new(HashMap::new()),
      entries: cursors
        .into_iter()
        .map(|(style, cursor)| (style, fingerprint(&cursor)))
        .collect(),
    }
  }

  #[allow(deprecated)]
  fn current(&self) -> CursorAppearance {
    let Some(cursor) = NSCursor::currentSystemCursor() else {
      return CursorAppearance {
        height: 0.0,
        hotspot_x: 0.0,
        hotspot_y: 0.0,
        style: CursorStyle::Custom,
        width: 0.0,
        picture: None,
      };
    };
    let hotspot = cursor.hotSpot();
    let size = cursor.image().size();
    let current = fingerprint(&cursor);
    let known = self.cache.borrow().get(&current).cloned();
    let (style, picture) = known.unwrap_or_else(|| {
      // An exact match is the system's own cursor; anything else - an older
      // design an application still draws, or one of its own - is read by
      // its shape, once, since the result is cached by the same fingerprint.
      // One that is none of the system's keeps its own picture.
      let style = self
        .entries
        .iter()
        .find_map(|(style, candidate)| (*candidate == current).then_some(*style))
        .unwrap_or_else(|| picture::recognised(&cursor));
      let picture = (style == CursorStyle::Custom)
        .then(|| picture::kept(&cursor))
        .flatten();
      let mut cache = self.cache.borrow_mut();
      // Apps ship arbitrary custom cursors, so the key space is unbounded; a
      // hard cap with a full flush beats an LRU here because a real working set
      // of cursors is tiny and a miss costs one fingerprint comparison pass.
      if cache.len() >= CACHE_LIMIT {
        cache.clear();
      }
      cache.insert(current, (style, picture.clone()));
      (style, picture)
    });
    CursorAppearance {
      height: size.height,
      hotspot_x: hotspot.x,
      hotspot_y: hotspot.y,
      style,
      width: size.width,
      picture,
    }
  }
}

fn run(stop: &AtomicBool, sink: &EventSink, ready: mpsc::Sender<Result<(), String>>) {
  let catalog = CursorCatalog::new();
  let ready = RefCell::new(Some(ready));
  let last_motion = Cell::new(None::<Instant>);
  let held = Held::default();
  let tap = Tap {
    name: "cursor-recorder",
    options: CGEventTapOptions::ListenOnly,
    events: vec![
      CGEventType::MouseMoved,
      CGEventType::LeftMouseDragged,
      CGEventType::RightMouseDragged,
      CGEventType::OtherMouseDragged,
      CGEventType::LeftMouseDown,
      CGEventType::LeftMouseUp,
      CGEventType::RightMouseDown,
      CGEventType::RightMouseUp,
      CGEventType::OtherMouseDown,
      CGEventType::OtherMouseUp,
    ],
  };
  let ran = tap.run(
    |event_type, event| {
      let at = Instant::now();
      if is_motion(event_type)
        && last_motion
          .get()
          .is_some_and(|last| at.saturating_duration_since(last) < MOVEMENT_INTERVAL)
      {
        return CallbackResult::Keep;
      }
      if is_motion(event_type) {
        last_motion.set(Some(at));
      }
      let event = raw_event(&catalog, event_type, event, at);
      if let RawCursorEventKind::Button { button, state, .. } = event.kind {
        held.note(button, state == ButtonState::Down);
      }
      sink(event);
      CallbackResult::Keep
    },
    // A button let go while the tap was off would stay pressed in the
    // recording.
    || {
      for button in held.take_released(|button| button_is_down(number(button))) {
        let release = RawCursorEventKind::Button {
          button,
          click_count: 1,
          state: ButtonState::Up,
        };
        if let Some(event) = current_event(&catalog, release) {
          sink(event);
        }
      }
    },
    |running| {
      if let Some(ready) = ready.borrow_mut().take() {
        let _ = ready.send(Ok(()));
      }
      let mut wrote_initial = false;
      let mut front = cidre::objc::ar_pool(FrontApp::new);
      while !stop.load(Ordering::Acquire) {
        // This is a plain `std::thread`, so it has no autorelease pool of its
        // own. Reading the cursor asks AppKit for `currentSystemCursor` and
        // its image on every poll and on every tap callback, all of which is
        // autoreleased; without a pool it accumulates for the whole recording
        // and is only released when the thread exits. One pool per poll keeps
        // it to the tick that made it.
        cidre::objc::ar_pool(|| {
          if !wrote_initial {
            wrote_initial = current_event(&catalog, RawCursorEventKind::Snapshot)
              .is_some_and(|event| sink(event));
          }
          running.pump(RUN_LOOP_POLL);
          if wrote_initial {
            if let Some(event) = current_event(&catalog, RawCursorEventKind::Appearance) {
              sink(event);
            }
            if front.switched() {
              if let Some(event) = current_event(&catalog, RawCursorEventKind::AppSwitch) {
                sink(event);
              }
            }
          }
        });
      }
    },
  );
  if ran.is_none() {
    if let Some(ready) = ready.borrow_mut().take() {
      let _ = ready.send(Err(
        "Could not listen for cursor events; Accessibility access is required".to_owned(),
      ));
    }
  }
}

pub(super) fn start(stop: Arc<AtomicBool>, sink: EventSink) -> Result<JoinHandle<()>, String> {
  let (ready, did_start) = mpsc::channel();
  let worker_stop = Arc::clone(&stop);
  let worker = std::thread::Builder::new()
    .name("screenwide-cursor-recorder".to_owned())
    .spawn(move || run(&worker_stop, &sink, ready))
    .map_err(|error| error.to_string())?;
  match did_start.recv_timeout(START_TIMEOUT) {
    Ok(Ok(())) => Ok(worker),
    Ok(Err(error)) => {
      let _ = worker.join();
      Err(error)
    }
    Err(_) => {
      stop.store(true, Ordering::Release);
      let _ = worker.join();
      Err("Cursor event recording did not start in time".to_owned())
    }
  }
}
