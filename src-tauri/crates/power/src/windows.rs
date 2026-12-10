// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

/// `ACLineStatus` off mains; on mains is 1, and unknown 255.
const OFFLINE: u8 = 0;

pub(super) fn on_mains() -> bool {
  let mut status = SYSTEM_POWER_STATUS::default();
  // SAFETY: `status` is a live structure the call fills in.
  let read = unsafe { GetSystemPowerStatus(&mut status) };
  read.is_err() || status.ACLineStatus != OFFLINE
}
