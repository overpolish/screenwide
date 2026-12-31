// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! When the shared devices are open. Each [`Workload`] has one, which opens
//! on first use and closes once nothing has used it for a minute and
//! nothing holds it: the driver keeps memory for a device's whole life, such
//! as the pools video decoding leaves behind, and only closing the device
//! gives it back. On integrated graphics that memory is the computer's RAM,
//! and an open device keeps a discrete graphics processor from switching
//! off. Where both workloads would open on the same graphics processor, they
//! share one device, which closes once neither has used it for that long.
//!
//! Whatever draws holds a [`Gpu`] handle while it lives, so the device stays
//! open under it. Caches of what is made on a device live in a
//! [`DeviceCache`], which lets go of its hold when the device would close
//! and is filled again on the next use. A device kept open ([`keep_open`]),
//! as the light one always is and the editor's is on mains power, keeps its
//! caches filled however long it is idle, unless it is to move to another
//! graphics processor (`moving`).

mod cache;
mod idle;
mod moving;
pub use cache::DeviceCache;
pub use idle::on_idle;
pub use moving::on_move;

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError, TryLockError};
use std::time::Instant;

use super::{Gpu, Workload};

#[cfg(target_os = "windows")]
const SLOTS: usize = 2;
#[cfg(not(target_os = "windows"))]
const SLOTS: usize = 1;

type Opened = Option<Result<Arc<Gpu>, String>>;

/// Each workload's device, or why it could not open. A failure is kept, so
/// every renderer reports the same reason instead of retrying a device that
/// cannot open.
static OPENED: [Mutex<Opened>; SLOTS] = [const { Mutex::new(None) }; SLOTS];
/// When each workload's device was last asked for, in milliseconds since
/// [`epoch`].
static LAST_USE: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
/// Whether each of [`WORKLOADS`] keeps its device open however long it is idle
/// ([`keep_open`]). By workload rather than by device, so that one letting go
/// of a device both share does not let go for the other.
static KEPT: [AtomicBool; WORKLOADS.len()] = [const { AtomicBool::new(false) }; WORKLOADS.len()];
const WORKLOADS: [Workload; 2] = [Workload::Light, Workload::Heavy];
static GENERATIONS: AtomicU64 = AtomicU64::new(0);
static WATCH: Once = Once::new();

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
  mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn epoch() -> Instant {
  static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
  *EPOCH.get_or_init(Instant::now)
}

fn now_ms() -> u64 {
  u64::try_from(epoch().elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Which slot `workload` keeps its device in: one each on Windows, one for
/// both elsewhere.
const fn slot(workload: Workload) -> usize {
  match workload {
    Workload::Light => 0,
    Workload::Heavy => SLOTS - 1,
  }
}

/// `workload`'s device, opened if it is not.
pub fn shared(workload: Workload) -> Result<Arc<Gpu>, String> {
  let index = slot(workload);
  LAST_USE[index].store(now_ms(), Ordering::Relaxed);
  let mut opened = lock(&OPENED[index]);
  if let Some(opened) = opened.as_ref() {
    return opened.clone();
  }
  let result = open(workload, index);
  *opened = Some(result.clone());
  drop(opened);
  WATCH.call_once(|| {
    let _ = std::thread::Builder::new()
      .name("screenwide-gpu-idle".to_owned())
      .spawn(idle::watch);
  });
  result
}

/// Opens `workload`'s device, or joins the other workload's open device
/// where `workload` would open on the same graphics processor.
fn open(workload: Workload, index: usize) -> Result<Arc<Gpu>, String> {
  // Not waited for: a device still opening there is opened for itself.
  let other = (0..SLOTS)
    .filter(|&other| other != index)
    .find_map(|other| match OPENED[other].try_lock() {
      Ok(opened) => opened.as_ref().and_then(|opened| opened.clone().ok()),
      Err(_) => None,
    });
  let join = other.as_ref().and_then(|gpu| gpu.adapter_id);
  let generation = GENERATIONS.fetch_add(1, Ordering::Relaxed);
  match pollster::block_on(Gpu::open(workload, generation, join))? {
    Some(gpu) => Ok(Arc::new(gpu)),
    None => other.ok_or_else(|| "The device to share has closed".to_owned()),
  }
}

/// A device for a picture drawn once and read back, which any device can
/// draw: the heavy one while it is open, as the editor keeps it, so nothing
/// else wakes; otherwise the light one.
pub fn shared_for_readback() -> Result<Arc<Gpu>, String> {
  let heavy = slot(Workload::Heavy);
  if let Ok(opened) = OPENED[heavy].try_lock() {
    if let Some(Ok(gpu)) = opened.as_ref() {
      LAST_USE[heavy].store(now_ms(), Ordering::Relaxed);
      return Ok(Arc::clone(gpu));
    }
  }
  shared(Workload::Light)
}

/// Starts opening `workload`'s device on a thread of its own, for a caller
/// that will draw soon but has other work first, such as an overlay that
/// freezes the desktop before drawing over it. Whatever asks for the device
/// meanwhile waits only for what is left of the opening.
pub fn open_soon(workload: Workload) {
  let index = slot(workload);
  LAST_USE[index].store(now_ms(), Ordering::Relaxed);
  // Held while another thread opens the device: it is on its way already.
  let opened = match OPENED[index].try_lock() {
    Ok(opened) => opened,
    Err(TryLockError::Poisoned(error)) => error.into_inner(),
    Err(TryLockError::WouldBlock) => return,
  };
  if opened.is_some() {
    return;
  }
  drop(opened);
  let _ = std::thread::Builder::new()
    .name("screenwide-gpu-open".to_owned())
    .spawn(move || {
      let _ = shared(workload);
    });
}

/// Keeps `workload`'s device open while it is idle, with everything its
/// caches hold, or lets it close again once it has been idle for
/// a minute, counted from now so nothing closes the moment it is let
/// go. Opens nothing. Where both workloads share one device, keeping either
/// keeps it.
pub fn keep_open(workload: Workload, keep: bool) {
  LAST_USE[slot(workload)].store(now_ms(), Ordering::Relaxed);
  for (each, kept) in WORKLOADS.iter().zip(&KEPT) {
    if *each == workload {
      kept.store(keep, Ordering::Relaxed);
    }
  }
}

/// Whether a workload with its device in one of the slots in `holders` keeps
/// it open. The light one does not hold back a device it is to move off.
fn is_kept(holders: &[usize], light_moves: bool) -> bool {
  WORKLOADS.iter().zip(&KEPT).any(|(&workload, kept)| {
    kept.load(Ordering::Relaxed)
      && holders.contains(&slot(workload))
      && !(light_moves && workload == Workload::Light)
  })
}

/// Every open device, each once, without opening any.
pub(crate) fn open_devices() -> Vec<Arc<Gpu>> {
  let mut devices: Vec<Arc<Gpu>> = Vec::new();
  for slot in &OPENED {
    if let Some(Ok(gpu)) = lock(slot).as_ref() {
      if !devices.iter().any(|open| Arc::ptr_eq(open, gpu)) {
        devices.push(Arc::clone(gpu));
      }
    }
  }
  devices
}

/// Counts a drawing surface on a device for as long as it lives. Each is
/// something on screen, or held for a window that will be, so its device
/// stays open and its caches stay filled while any exists: a window left
/// untouched calls nothing, and would otherwise look idle.
pub(crate) struct LiveSurface(Arc<AtomicUsize>);

impl LiveSurface {
  pub(crate) fn new(gpu: &Gpu) -> Self {
    gpu.live_surfaces.fetch_add(1, Ordering::AcqRel);
    Self(Arc::clone(&gpu.live_surfaces))
  }
}

impl Drop for LiveSurface {
  fn drop(&mut self) {
    self.0.fetch_sub(1, Ordering::AcqRel);
  }
}

#[cfg(all(test, not(target_os = "windows")))]
mod tests {
  use super::*;

  #[test]
  fn letting_the_editor_go_leaves_a_shared_device_kept_for_light_work() {
    let shared = [slot(Workload::Light)];
    assert_eq!(slot(Workload::Heavy), shared[0]);
    keep_open(Workload::Light, true);
    keep_open(Workload::Heavy, true);
    keep_open(Workload::Heavy, false);
    assert!(is_kept(&shared, false));
    // Work that stays put still holds back a device light work would leave.
    assert!(!is_kept(&shared, true));
    keep_open(Workload::Heavy, true);
    assert!(is_kept(&shared, true));
    keep_open(Workload::Heavy, false);
    keep_open(Workload::Light, false);
    assert!(!is_kept(&shared, false));
  }
}
