// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;

pub struct SurfaceState {
  /// The published arrow chrome and any drag over it.
  pub(super) annotation: annotation::AnnotationState,
  pub backdrop: [f64; 4],
  pub editor_active: bool,
  /// A crop window being drawn from a press outside the current one. Set on
  /// the press, and taken when the gesture ends or is cancelled.
  pub crop_draw: Option<CropDrawStart>,
  /// The immutable workspace state a live Frame resize re-flows from, and the
  /// marker that the native side - not the DOM - owns the pane geometry.
  pub frame_resize: Option<FrameResizeStart>,
  /// A Frame resize has ended and its committed layout has not arrived yet:
  /// that layout keeps the rebased transform instead of restoring one.
  pub frame_resize_committed: bool,
  pub gesture: Option<ActiveGesture>,
  pub last_pointer: (f64, f64),
  /// The last pointer sample of a press, read on the selected layer, that
  /// landed on it rather than past its horizon: where a release past the
  /// horizon ends what the press holds.
  pub drag_reading: (f64, f64),
  /// The modifiers held as of the pointer event being handled.
  pub modifiers: Modifiers,
  /// The shortcut modifier (Command, Ctrl on Windows) is spent on holding
  /// Select, which began with nothing chosen: presses read it as up, neither
  /// a toggle nor a snap, until it is let go.
  pub(super) shortcut_spent: bool,
  /// The editor holds Select under the shortcut modifier
  /// (`WorkspaceEditor::set_select_held`): the chosen layer's chrome stays
  /// down for as long as it is held, so a shortcut typed with the modifier
  /// (⌘Z) flashes nothing, and a press on that layer draws a band.
  pub(super) select_held: bool,
  /// A live layer Move that may grow its canvas under Alt (the Metal
  /// backend's `selectionMoveTargetsStart` / `selectionMoveAutoFitActive`).
  /// `None` once the move ends or an Alt release commits the grown canvas.
  pub move_auto_fit: Option<MoveAutoFit>,
  /// Objects picked in the camera, while they are.
  pub(super) object_picking: object_picking::ObjectPicking,
  pub panes: Vec<Option<Pane>>,
  pub scale: f64,
  pub selection: Option<PreviewSelection>,
  pub selection_snapping_enabled: bool,
  /// The short-video app's interface and the phone laid over the first
  /// pane's canvas, never exported, with the canvas size it was chosen for:
  /// drawn only while the canvas on screen has that shape, so a switch of
  /// format never shows it over the canvas being left.
  pub platform_overlay: screenwide_platform_overlays::OverlayRequest,
  pub platform_overlay_canvas: (u32, u32),
  pub(super) selection_snap_guide_x: Option<snapping::SnapGuide>,
  pub(super) selection_snap_guide_y: Option<snapping::SnapGuide>,
  /// Whether a press picks layers the way the select tool does. Off while a
  /// drawing tool is in hand, when the targets only say which picture a fresh
  /// annotation is drawn on.
  pub selection_hit_testing: bool,
  pub selection_targets: Vec<PreviewSelection>,
  /// The rotation gizmo's held ring and the ring the pointer rests on.
  pub(super) turn: turn::TurnState,
  /// The viewport the editor lays out in: the page's, carried to the
  /// window's present size while the page's next layout is on its way.
  pub viewport: PreviewSurfaceRect,
  pub(super) window_follow: window_follow::WindowFollow,
  /// How round the viewport's corners are where it meets the chrome.
  pub viewport_corners: PreviewSurfaceCorners,
  /// Recording marker layouts fill the viewport even above one point per
  /// output pixel; screenshot marker layouts stop at native size.
  pub workspace_allows_upscale: bool,
  pub workspace_natural_size: Option<(u32, u32)>,
  pub workspace_transform: WorkspaceTransform,
  pub workspace_transforms: HashMap<(u32, u32), WorkspaceTransform>,
  pub workspace: WorkspaceDraw,
}

impl Default for SurfaceState {
  fn default() -> Self {
    Self {
      annotation: Default::default(),
      backdrop: [0.09, 0.09, 0.10, 1.0],
      crop_draw: None,
      editor_active: false,
      frame_resize: None,
      frame_resize_committed: false,
      move_auto_fit: None,
      object_picking: Default::default(),
      gesture: None,
      last_pointer: (0.0, 0.0),
      drag_reading: (0.0, 0.0),
      modifiers: Modifiers::default(),
      shortcut_spent: false,
      select_held: false,
      panes: Vec::new(),
      scale: 1.0,
      selection: None,
      selection_snapping_enabled: false,
      platform_overlay: Default::default(),
      platform_overlay_canvas: (0, 0),
      selection_snap_guide_x: None,
      selection_snap_guide_y: None,
      selection_hit_testing: false,
      selection_targets: Vec::new(),
      turn: Default::default(),
      viewport: PreviewSurfaceRect {
        height: 0.0,
        width: 0.0,
        x: 0.0,
        y: 0.0,
      },
      window_follow: Default::default(),
      viewport_corners: PreviewSurfaceCorners::default(),
      workspace_allows_upscale: false,
      workspace_transform: WorkspaceTransform::default(),
      workspace_natural_size: None,
      workspace_transforms: HashMap::new(),
      workspace: Default::default(),
    }
  }
}

#[derive(Clone, Copy)]
pub struct EditorGesture {
  pub edges: u32,
  pub last_delta: (f64, f64),
  pub last_scale: f64,
  pub operation: SelectionGestureOperation,
  pub pane_start: PreviewSurfaceRect,
  pub pointer_start: (f64, f64),
  pub selection_start: PreviewSelection,
  /// A turned layer's resize, measured against the layer as the press found
  /// it drawn; `None` for any other gesture, and for a layer drawn upright.
  pub start_turn: Option<super::turn::TurnedStart>,
  /// The frame drawn for this drag has placed the pane itself, as a scene
  /// does: the chrome keeps the box that frame drew, which a later frame
  /// replaces, rather than the box each sample asks for.
  pub follows_frame: bool,
}

/// Everything a Frame resize needs to stay reversible and drift-free: the
/// pane rectangles, the workspace transform and the canvas size as they were
/// when the drag began. Every pointer move re-derives the whole workspace
/// from these, exactly as the macOS surface re-derives it from
/// `selectionFramePaneStarts` / `selectionFrameZoomStart`, so a rebased zoom
/// can never feed back into the next move's geometry.
pub struct FrameResizeStart {
  pub natural_size: Option<(u32, u32)>,
  pub pane_rects: Vec<(usize, PreviewSurfaceRect)>,
  pub transform: WorkspaceTransform,
  /// For a Frame resize, the narrowest and shortest the dragged canvas can
  /// be drawn while what it holds stays within reach of it, in display
  /// points, for each way its corner can move: with the far edge, about the
  /// middle, with the near edge (`screenwide_output::narrowest_in_reach`).
  /// The canvas is never stored smaller, so it is never drawn smaller.
  pub reach: Option<[(f64, f64); 3]>,
}

/// What an Alt-drag auto-fit derives every sample from. The layer targets are
/// the mouse-down set in mouse-down canvas units: React re-lays the targets
/// out in each grown canvas meanwhile, and re-using those would compound the
/// renormalisation and collapse the selection.
pub struct MoveAutoFit {
  /// Alt was held on the previous sample, so the canvas is currently grown
  /// and a release has to commit it.
  pub active: bool,
  /// The bounds the last auto-fit sample grew the canvas to, in the current
  /// starts' canvas units, so a commit can re-express the starts in the
  /// committed canvas and Alt can grow it again from there.
  pub last_bounds: Option<PreviewSurfaceRect>,
  /// The composed canvas size at mouse-down, in output pixels, so the grown
  /// box snaps outward to whole pixels exactly like the canvas the managers
  /// fit (`fit_workspace_to_items` / `fit_canvas_to_layers`).
  pub natural_size: Option<(f64, f64)>,
  pub targets_start: Vec<PreviewSelection>,
}

/// Where a drawn crop window is anchored, in pane fractions, and whether the
/// press has travelled far enough to begin the gesture. A press that never
/// does is a plain click and leaves the crop alone.
#[derive(Clone, Copy)]
pub struct CropDrawStart {
  pub anchor: (f64, f64),
  pub begun: bool,
}

#[derive(Clone, Copy)]
#[allow(clippy::large_enum_variant)]
pub enum ActiveGesture {
  Pan {
    pointer_start: (f64, f64),
    transform_start: WorkspaceTransform,
  },
  Selection(EditorGesture),
}

#[derive(Default)]
pub struct EditorCallbacks {
  pub annotation_gesture: Option<AnnotationGestureCallback>,
  pub annotation_hover: Option<AnnotationHoverCallback>,
  pub annotation_text: Option<AnnotationTextCallback>,
  pub context_menu: Option<ContextMenuCallback>,
  pub gesture: Option<SelectionGestureCallback>,
  pub pointer_press: Option<PointerPressCallback>,
  pub selection: Option<SelectionCallback>,
  pub object_pick: Option<screenwide_compositor::object_picking::ObjectPickCallback>,
}

pub struct SurfaceInner {
  /// Open `present_batch` guards. While positive, presents park their frames
  /// on the pane and the closing guard publishes every frame and every
  /// pending geometry in one flush (the analogue of the macOS
  /// single-`CATransaction` batch).
  pub batch_depth: AtomicU32,
  /// A change to what is on screen that was left for the next batch flush to
  /// commit, such as the hides `finish_layout` defers inside an open batch. A
  /// flush that only presented frames has nothing to commit: drawn frames
  /// reach the screen on their own, and a commit-and-wait per flush is a
  /// display tick of latency on every pointer sample of an arrow drag.
  pub commit_pending: std::sync::atomic::AtomicBool,
  pub selection_pending: std::sync::atomic::AtomicBool,
  pub callbacks: Mutex<EditorCallbacks>,
  pub state: Mutex<SurfaceState>,
  pub host: Box<dyn Host>,
  /// How the selection chrome is changing from one thing to another. Locked
  /// only with `state` held, after it.
  pub(crate) chrome_fade: Mutex<chrome_fade::ChromeFade>,
  /// The platform overlay drawn to pixels on a thread. Locked after `state`
  /// where both are held.
  pub(crate) overlay_raster: Mutex<super::overlay_raster::OverlayRaster>,
  /// How the platform overlay is fading in, out or across. Locked after
  /// `state` and `chrome_fade` where they are held.
  pub(crate) overlay_fade: Mutex<super::overlay_fade::OverlayFade>,
  /// A thread is waiting to draw the workspace again once the pipelines a
  /// frame was drawn without are built (`workspace_draw::redraw_when_ready`).
  pub(crate) awaiting_pipelines: std::sync::atomic::AtomicBool,
  /// The surface itself, for a change-over to redraw it from a thread.
  pub(crate) this: std::sync::Weak<SurfaceInner>,
}

impl SurfaceInner {
  pub fn new(host: Box<dyn Host>, state: SurfaceState) -> Arc<Self> {
    Arc::new_cyclic(|this| Self {
      batch_depth: AtomicU32::new(0),
      commit_pending: false.into(),
      selection_pending: false.into(),
      callbacks: Mutex::default(),
      state: Mutex::new(state),
      host,
      overlay_raster: Mutex::default(),
      overlay_fade: Mutex::default(),
      chrome_fade: Mutex::default(),
      awaiting_pipelines: false.into(),
      this: this.clone(),
    })
  }
}
