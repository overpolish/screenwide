// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: Elastic-2.0

use super::*;

/// Port of the eight `native_osc_ruler_*` pulls.
/// macOS needed a count-then-fill C convention; here the document hands back
/// vectors, so one pass produces the whole draw set.
pub(super) fn pull_ruler(context: &Context) -> Option<RulerData> {
  if context.runtime.purpose != Purpose::Ruler {
    return None;
  }
  let app = context.runtime.window.app_handle();
  Some(ruler_data(&app.state::<crate::ruler::RulerState>()))
}

/// The next session starts with no key held, label dragged or pan under way.
/// The overlay is kept between sessions, and one closed mid-gesture never sees
/// the key-up or release that would have cleared them.
pub(crate) fn reset_ruler_input(window: &WebviewWindow) -> bool {
  with_context(window, |context| {
    context.is_ruler()
      && context
        .ruler
        .lock()
        .map(|mut session| *session = RulerSession::default())
        .is_ok()
  })
  .unwrap_or(false)
}

/// Every dataset a frame draws, read off `state`.
pub(crate) fn ruler_data(state: &crate::ruler::RulerState) -> RulerData {
  let (centerlines, inner_objects) = state.center_aids();
  RulerData {
    measurements: state.measurements().iter().map(Into::into).collect(),
    viewports: state.viewports().iter().map(Into::into).collect(),
    probes: state.probes().iter().map(Into::into).collect(),
    guides: state.guides().iter().map(Into::into).collect(),
    guide_gaps: state.guide_gaps().iter().map(Into::into).collect(),
    radii: state.radii().iter().map(Into::into).collect(),
    centerlines: centerlines.iter().map(Into::into).collect(),
    inner_objects: inner_objects.iter().map(Into::into).collect(),
  }
}

/// The timers a ruler result asks for once it is on the surfaces.
pub(crate) struct RulerApplied {
  pub animating: bool,
  pub copied: bool,
  pub tolerance_started: bool,
}

/// Port of `screenwide_region_osc_apply_ruler_result`:
/// pull every dataset, mirror the flags onto each surface, diff, re-assign the
/// label pools and redraw.
pub(crate) fn apply_ruler_result(context: &Context, result: &OscResult) -> bool {
  if result.ruler_flags & 1 == 0 {
    return false;
  }
  let Some(data) = pull_ruler(context) else {
    return false;
  };
  let Ok(mut set) = context.surfaces.lock() else {
    return false;
  };
  let hwnd = set.root_hwnd();
  let applied = apply_ruler_data(set.all_mut().collect(), &data, result);
  drop(set);

  if applied.animating {
    host().set_timer(hwnd, input::RULER_SETTLE_TIMER, 16);
  }
  if applied.copied {
    host().set_timer(
      hwnd,
      input::RULER_COPIED_TIMER,
      ruler::EXPIRY.as_millis() as u32,
    );
  }
  if applied.tolerance_started {
    host().set_timer(
      hwnd,
      input::RULER_TOLERANCE_TIMER,
      ruler::EXPIRY.as_millis() as u32,
    );
  }
  true
}

/// Mirrors a ruler result onto `surfaces`, the root first, and redraws them.
pub(crate) fn apply_ruler_data(
  mut surfaces: Vec<&mut Surface>,
  data: &RulerData,
  result: &OscResult,
) -> RulerApplied {
  let now = Instant::now();
  let crosshair = result.ruler_flags & 2 != 0;
  let copied = result.ruler_flags & 4 != 0;
  let interaction_active = result.ruler_flags & 64 != 0;
  let tolerance_requested = result.ruler_flags & 8 != 0;
  let tolerance_mode = (result.ruler_flags >> 4) & 3;
  let (hover_key, hover_opacity) = ruler::hovered_artifact_key(data);
  let animating = ruler::animation_active(data, result.ruler_flags);
  let (tolerance_started, hover_started) = match surfaces.first() {
    Some(root) => {
      let tolerance_started = tolerance_requested
        && (!root.ruler.tolerance_visible || root.ruler.tolerance_mode != tolerance_mode);
      let hover_started = if root.ruler.hovered_artifact_key() != hover_key {
        now
      } else {
        root.ruler.hover_started()
      };
      (tolerance_started, hover_started)
    }
    None => (false, now),
  };

  let mut world = Vec::new();
  for surface in surfaces.iter_mut() {
    let viewport = data
      .viewports
      .iter()
      .find(|viewport| viewport.display_id == surface.display_id);
    let zoom = viewport.map_or(1.0, |viewport| viewport.zoom);
    let origin = viewport.map_or_else(Point::default, |viewport| Point {
      x: viewport.origin_x,
      y: viewport.origin_y,
    });
    let viewport_changed =
      surface.ruler.viewport_zoom != zoom || surface.ruler.viewport_origin != origin;
    surface.ruler.viewport_zoom = zoom;
    surface.ruler.viewport_origin = origin;
    surface.ruler.visible = true;
    surface.ruler.crosshair = crosshair;
    surface.ruler.interaction_active = interaction_active;
    surface.ruler.color = result.ruler_color;
    let offset = surface.desktop_offset();
    surface.ruler.point = Point {
      x: result.x - offset.x,
      y: result.y - offset.y,
    };
    if tolerance_requested {
      surface.ruler.tolerance_mode = tolerance_mode;
    }
    surface.ruler.tolerance_visible = tolerance_requested;
    surface
      .ruler
      .set_tolerance(tolerance_requested, tolerance_started, now);
    surface
      .ruler
      .set_hover(hover_key, hover_opacity, hover_started);
    surface.ruler.replace_data(data, viewport_changed);
    surface.ruler.set_copied(copied, now);
    let bounds = surface.logical_size();
    world.push(surface.ruler.visible_world_rect(offset, bounds));
  }
  // Which display owns a label can only be answered with every viewport in
  // hand, so the four pools are assigned here rather than per surface.
  let owned = ruler::assign_labels(&world, data);
  for (index, surface) in surfaces.iter_mut().enumerate() {
    surface
      .ruler
      .set_labels(owned.get(index).cloned().unwrap_or_default());
    // The loupe follows the pointer inside the one swap chain, so every ruler
    // result redraws; macOS could skip the world pass because its readout was
    // a separate layer.
    surface.draw();
  }
  RulerApplied {
    animating,
    copied,
    tolerance_started,
  }
}

/// The 16ms settle frame macOS scheduled with `dispatch_after`
///.
pub(crate) fn ruler_settle_frame(context: &Context) {
  let live = with_set(context, |set| {
    set.root_mut().input_enabled && set.root_mut().visible
  })
  .unwrap_or(false);
  if !live {
    return;
  }
  let result = dispatch_input(context, 15, Point::default(), 0);
  if result.status != 255 {
    apply_ruler_result(context, &result);
  }
}

/// The copied checkmark's 900ms expiry.
pub(crate) fn ruler_expire_copied(context: &Context) {
  with_set(context, |set| {
    let now = Instant::now();
    for surface in set.all_mut() {
      surface.ruler.set_copied(false, now);
      surface.draw();
    }
  });
}

/// The tolerance notice's 900ms expiry.
pub(crate) fn ruler_expire_tolerance(context: &Context) {
  with_set(context, |set| {
    let now = Instant::now();
    for surface in set.all_mut() {
      surface.ruler.tolerance_visible = false;
      surface.ruler.set_tolerance(false, false, now);
      surface.draw();
    }
  });
}

pub(super) fn with_set<T>(context: &Context, work: impl FnOnce(&mut SurfaceSet) -> T) -> Option<T> {
  context.surfaces.lock().ok().map(|mut set| work(&mut set))
}

/// Port of `screenwide_region_osc_ruler_refresh_pointer`:
/// re-samples the pointer so the readout resumes without waiting for a move.
pub(crate) fn refresh_ruler_pointer(window: &WebviewWindow) -> bool {
  let Some(context) = context_arc(window) else {
    return false;
  };
  let Some(pointer) = surface::cursor_position() else {
    return false;
  };
  let target = with_set(&context, |set| {
    set
      .all_mut()
      .find(|surface| {
        surface.input_enabled && surface.visible && surface.contains_screen_point(pointer)
      })
      .map(|surface| {
        let (x, y) = surface.screen_to_client(pointer.x, pointer.y);
        surface.desktop_point(surface.logical_point(x, y))
      })
  })
  .flatten();
  let Some(point) = target else {
    return false;
  };
  let result = dispatch_input(&context, 1, point, 0);
  if result.status == 255 {
    return false;
  }
  apply_ruler_result(&context, &result)
}

/// Sends `phase` to the Ruler on `window` as its key would, for a press that
/// comes from somewhere other than the keyboard, such as the island.
/// Answers whether the Ruler took it.
pub(crate) fn ruler_phase(window: &WebviewWindow, phase: u32) -> bool {
  let Some(context) = context_arc(window) else {
    return false;
  };
  let result = dispatch_input(&context, phase, Point::default(), 0);
  if result.status == 255 {
    return false;
  }
  apply_ruler_result(&context, &result)
}

/// Port of `screenwide_region_osc_ruler_set_transient_chrome`
///: hides the loupe and the live probes while a
/// screenshot is being taken through the frozen desktop.
pub(crate) fn set_ruler_transient_chrome(window: &WebviewWindow, visible: bool) -> bool {
  with_surfaces(window, |set| {
    for surface in set.all_mut() {
      surface.ruler.transient_chrome = visible;
      surface.draw();
    }
  })
  .is_some()
}
