// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

mod caret;
mod classifier;

use core_graphics::event::{
  CGEvent, CGEventFlags, CGEventTapOptions, CGEventType, CallbackResult, EventField,
};
use screenwide_event_tap::{key_is_down, Held, Tap};

use super::{EventSink, FocusContext, RawKeyboardEvent, RawKeyboardEventKind};

const EVENT_QUEUE_CAPACITY: usize = 128;
const RUN_LOOP_POLL: Duration = Duration::from_millis(25);
const START_TIMEOUT: Duration = Duration::from_secs(2);
/// How often the caret is read while typing: the writer keeps it a few
/// times a second, and each read asks the app in front.
const CARET_EVERY: Duration = Duration::from_millis(150);

#[derive(Clone, Copy)]
struct PendingKeyDown {
  at: Instant,
  flags: CGEventFlags,
  focus: FocusContext,
  is_repeat: bool,
  key_code: u16,
  kind: classifier::PendingKind,
}

fn run(stop: &AtomicBool, sink: &EventSink, ready: mpsc::Sender<Result<(), String>>) {
  let ready = RefCell::new(Some(ready));
  let (events, pending) = mpsc::sync_channel::<PendingKeyDown>(EVENT_QUEUE_CAPACITY);
  let cached_focus = Rc::new(Cell::new(FocusContext::Unknown));
  let event_focus = Rc::clone(&cached_focus);
  let interrupted = Cell::new(false);
  let tap = Tap {
    name: "keyboard-recorder",
    options: CGEventTapOptions::ListenOnly,
    events: vec![
      CGEventType::KeyDown,
      CGEventType::KeyUp,
      CGEventType::FlagsChanged,
    ],
  };
  let ran = tap.run(
    move |event_type, event: &CGEvent| {
      let key_code = event
        .get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE)
        .clamp(0, i64::from(u16::MAX)) as u16;
      let _ = events.try_send(PendingKeyDown {
        at: Instant::now(),
        flags: event.get_flags(),
        focus: event_focus.get(),
        is_repeat: event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) != 0,
        key_code,
        kind: match event_type {
          CGEventType::KeyUp => classifier::PendingKind::KeyUp,
          CGEventType::FlagsChanged => classifier::PendingKind::FlagsChanged,
          _ => classifier::PendingKind::KeyDown,
        },
      });
      CallbackResult::Keep
    },
    || interrupted.set(true),
    |running| {
      if let Some(ready) = ready.borrow_mut().take() {
        let _ = ready.send(Ok(()));
      }
      let held = Held::default();
      let mut caret_read: Option<(Instant, Option<super::CaretRect>)> = None;
      while !stop.load(Ordering::Acquire) {
        cached_focus.set(classifier::focus_context());
        running.pump(RUN_LOOP_POLL);
        while let Ok(event) = pending.try_recv() {
          let focus = FocusContext::conservative(event.focus, classifier::focus_context());
          let Some(event_kind) =
            classifier::event_kind(event.kind, event.key_code, event.flags, event.is_repeat)
          else {
            continue;
          };
          held.note(
            event.key_code,
            match event_kind {
              RawKeyboardEventKind::KeyDown { .. } => true,
              RawKeyboardEventKind::KeyUp => false,
              RawKeyboardEventKind::FlagsChanged { is_down, .. } => is_down,
            },
          );
          let types = focus == FocusContext::Text
            && matches!(
              event_kind,
              RawKeyboardEventKind::KeyDown {
                is_printable: true,
                is_repeat: false,
              }
            );
          let caret = if types {
            if caret_read.is_none_or(|(at, _)| at.elapsed() >= CARET_EVERY) {
              caret_read = Some((Instant::now(), caret::caret()));
            }
            caret_read.and_then(|(_, caret)| caret)
          } else {
            None
          };
          sink(RawKeyboardEvent {
            at: event.at,
            caret,
            focus,
            kind: event_kind,
            key_code: event.key_code,
            modifiers: classifier::modifiers(event.flags),
          });
        }
        // A key let go while the tap was off would stay held in the
        // recording, and its next press would be taken for a repeat.
        if interrupted.take() {
          for key_code in held.take_released(key_is_down) {
            sink(RawKeyboardEvent {
              at: Instant::now(),
              caret: None,
              focus: cached_focus.get(),
              kind: RawKeyboardEventKind::KeyUp,
              key_code,
              modifiers: Vec::new(),
            });
          }
        }
      }
    },
  );
  if ran.is_none() {
    if let Some(ready) = ready.borrow_mut().take() {
      let _ = ready.send(Err(
        "Could not listen for keyboard events; Accessibility access is required".to_owned(),
      ));
    }
  }
}

pub(super) fn start(stop: Arc<AtomicBool>, sink: EventSink) -> Result<JoinHandle<()>, String> {
  let (ready, did_start) = mpsc::channel();
  let worker_stop = Arc::clone(&stop);
  let worker = std::thread::Builder::new()
    .name("screenwide-keyboard-recorder".to_owned())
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
      Err("Keyboard shortcut recording did not start in time".to_owned())
    }
  }
}
