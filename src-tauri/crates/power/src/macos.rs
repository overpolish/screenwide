// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

use core_foundation::base::{CFRelease, CFTypeRef, TCFType};
use core_foundation::string::{CFString, CFStringRef};

/// `kIOPMBatteryPowerKey`, what the providing source reads on battery.
const BATTERY: &str = "Battery Power";

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
  fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
  fn IOPSGetProvidingPowerSourceType(snapshot: CFTypeRef) -> CFStringRef;
}

pub(super) fn on_mains() -> bool {
  // SAFETY: the snapshot is copied here and released once read; the source's
  // name belongs to it, so it is retained for as long as it is compared.
  unsafe {
    let snapshot = IOPSCopyPowerSourcesInfo();
    if snapshot.is_null() {
      return true;
    }
    let source = IOPSGetProvidingPowerSourceType(snapshot);
    let on_battery = !source.is_null() && CFString::wrap_under_get_rule(source) == BATTERY;
    CFRelease(snapshot);
    !on_battery
  }
}
