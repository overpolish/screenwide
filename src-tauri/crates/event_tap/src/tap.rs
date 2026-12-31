// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::Cell;
use std::ptr;
use std::time::{Duration, Instant};

use core_foundation::base::TCFType;
use core_foundation::mach_port::CFMachPortRef;
use core_foundation::runloop::{kCFRunLoopCommonModes, kCFRunLoopDefaultMode, CFRunLoop};
use core_graphics::event::{
  CGEvent, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType,
  CallbackResult,
};

use crate::watch::{report, Cause, Watch};

/// How often a tap is asked whether it is on. The system says when it turns
/// one off, so this only catches what it did not say; asking is a round trip
/// to the window server, too slow for every turn of a run loop.
const CHECK_EVERY: Duration = Duration::from_secs(1);

extern "C" {
  fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
  fn CGEventTapIsEnabled(tap: CFMachPortRef) -> bool;
  fn CGPreflightListenEventAccess() -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
  fn AXIsProcessTrusted() -> u8;
}

/// A tap where input enters the window server, ahead of every application.
pub struct Tap {
  /// Names the tap in reports.
  pub name: &'static str,
  pub options: CGEventTapOptions,
  pub events: Vec<CGEventType>,
}

/// A tap while its body runs.
pub struct Running<'a> {
  check: &'a dyn Fn(),
}

impl Running<'_> {
  /// Handles events for `duration`, then sees that the tap is still on.
  /// Returns early when the run loop is stopped.
  pub fn pump(&self, duration: Duration) {
    // SAFETY: a constant the framework defines.
    CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, duration, false);
    (self.check)();
  }
}

impl Tap {
  /// Runs the tap on this thread for as long as `body` does, which must
  /// [`pump`](Running::pump) it. `on_event` holds up the input it is given
  /// until it returns. `on_interrupted` runs when the system has turned the
  /// tap off, before it is turned back on: events were missed, releases
  /// among them. `None` when the tap could not be made, which takes
  /// Accessibility access.
  pub fn run<R>(
    self,
    on_event: impl Fn(CGEventType, &CGEvent) -> CallbackResult,
    on_interrupted: impl Fn(),
    body: impl FnOnce(&Running) -> R,
  ) -> Option<R> {
    let Self {
      name,
      options,
      events,
    } = self;
    let port: Cell<CFMachPortRef> = Cell::new(ptr::null_mut());
    let watch = Watch::default();
    let found_off = |cause| {
      watch.found_off(
        name,
        cause,
        &on_interrupted,
        || turn_on(port.get(), options),
        report,
      );
    };
    // SAFETY: the tap runs on this thread's run loop alone and is dropped
    // before everything its callback borrows.
    let tap = unsafe {
      CGEventTap::new_unchecked(
        CGEventTapLocation::HID,
        CGEventTapPlacement::HeadInsertEventTap,
        options,
        events,
        |_, event_type, event| {
          match event_type {
            CGEventType::TapDisabledByTimeout => found_off(Cause::Timeout),
            CGEventType::TapDisabledByUserInput => found_off(Cause::UserInput),
            _ => {
              let started = Instant::now();
              let result = on_event(event_type, event);
              watch.took(started.elapsed());
              return result;
            }
          }
          CallbackResult::Keep
        },
      )
    }
    .ok()?;
    let source = tap.mach_port().create_runloop_source(0).ok()?;
    port.set(tap.mach_port().as_concrete_TypeRef());
    // SAFETY: a constant the framework defines.
    CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
    tap.enable();

    let checked = Cell::new(Instant::now());
    let check = || {
      if checked.get().elapsed() < CHECK_EVERY {
        return;
      }
      checked.set(Instant::now());
      // SAFETY: the port of the tap, alive until this function returns.
      if !unsafe { CGEventTapIsEnabled(port.get()) } {
        found_off(Cause::Unreported);
      }
    };
    let result = body(&Running { check: &check });
    drop(tap);
    Some(result)
  }
}

/// Turns the tap on and answers whether it is. Without the access it needs it
/// is left off until that is given back: a tap that filters input it may no
/// longer see holds up the keyboard and mouse for everyone.
fn turn_on(port: CFMachPortRef, options: CGEventTapOptions) -> bool {
  // SAFETY: these read the process's own access.
  let trusted = unsafe { AXIsProcessTrusted() } != 0;
  let may_listen = trusted
    || (matches!(options, CGEventTapOptions::ListenOnly)
      && unsafe { CGPreflightListenEventAccess() });
  if !may_listen {
    return false;
  }
  // SAFETY: the port of a tap that is alive while its callback or body runs.
  unsafe {
    CGEventTapEnable(port, true);
    CGEventTapIsEnabled(port)
  }
}
