// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! The power source is read on macOS and Windows only.

pub(super) fn on_mains() -> bool {
  true
}
