// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! Closing the devices nothing uses.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use super::super::{Gpu, Workload};
use super::{
  cache, is_kept, lock, moving, now_ms, open_devices, slot, Opened, LAST_USE, OPENED, SLOTS,
};

/// How long a device stays open after its last use, so closing and reopening
/// something in quick succession does not reopen the device.
const IDLE_RELEASE: Duration = Duration::from_secs(60);
/// How often an idle device is looked at.
const IDLE_CHECK: Duration = Duration::from_secs(15);

pub(super) fn watch() {
  loop {
    std::thread::sleep(IDLE_CHECK);
    // Metal autoreleases some of what the device frees, and this thread
    // lives as long as the app, so only a pool of its own ever empties.
    #[cfg(target_os = "macos")]
    objc2::rc::autoreleasepool(|_| close_unused());
    #[cfg(not(target_os = "macos"))]
    close_unused();
  }
}

/// Asked to let go of what they hold on a workload's device once it has been
/// idle, such as views kept for windows that are hidden; whatever they still
/// hold keeps the device open until the next check.
type IdleHook = (Workload, fn());
static IDLE_HOOKS: Mutex<Vec<IdleHook>> = Mutex::new(Vec::new());

/// Has `hook` called each time `workload`'s device has been idle for long
/// enough to close, before it is closed.
pub fn on_idle(workload: Workload, hook: fn()) {
  lock(&IDLE_HOOKS).push((workload, hook));
}

/// Closes each device that every workload on it has left idle, if nothing
/// but this module and the caches holds it.
fn close_unused() {
  let now = now_ms();
  for gpu in open_devices() {
    let holders: Vec<usize> = (0..SLOTS).filter(|&index| holds(index, &gpu)).collect();
    let idle = holders.iter().all(|&index| {
      now.saturating_sub(LAST_USE[index].load(Ordering::Relaxed)) >= IDLE_RELEASE.as_millis() as u64
    });
    if !idle {
      continue;
    }
    let light_moves = holders.contains(&slot(Workload::Light)) && moving::is_due(&gpu);
    if is_kept(&holders, light_moves) {
      continue;
    }
    let hooks = lock(&IDLE_HOOKS).clone();
    for (workload, hook) in hooks {
      if holders.contains(&slot(workload)) {
        hook();
      }
    }
    // A hook's surfaces may go a moment later, on the thread that owns them;
    // the next check finds them gone.
    if gpu.live_surfaces.load(Ordering::Acquire) > 0 {
      continue;
    }
    // The caches let go first; whatever still uses what they made keeps it,
    // and with it the device.
    cache::lend_all(gpu.generation);
    if close(gpu, &holders) && light_moves {
      moving::moved();
    }
  }
}

fn holds(index: usize, gpu: &Arc<Gpu>) -> bool {
  matches!(lock(&OPENED[index]).as_ref(), Some(Ok(held)) if Arc::ptr_eq(held, gpu))
}

/// Takes `gpu` out of the slots in `holders` and closes it, if they and the
/// caller are all that hold it. Answers whether it closed.
fn close(gpu: Arc<Gpu>, holders: &[usize]) -> bool {
  // Locked together, so nothing takes a hold between the count and the take.
  let mut opened: Vec<MutexGuard<'_, Opened>> =
    holders.iter().map(|&index| lock(&OPENED[index])).collect();
  let held_here = opened
    .iter()
    .filter(|slot| matches!(slot.as_ref(), Some(Ok(held)) if Arc::ptr_eq(held, &gpu)))
    .count();
  if held_here != holders.len() || Arc::strong_count(&gpu) != holders.len() + 1 {
    return false;
  }
  for slot in &mut opened {
    **slot = None;
  }
  drop(opened);
  // Work still in flight finishes before the device goes.
  let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
  true
}
