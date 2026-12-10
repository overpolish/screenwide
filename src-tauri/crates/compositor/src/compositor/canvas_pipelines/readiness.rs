// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! When a preview's canvas pipelines are built, and what its frames draw
//! while one is not. Even from what the build compiled, a pipeline costs the
//! graphics driver a pass of its own, which takes seconds done afresh (see
//! the parent module's notes), and a preview draws on the thread its window
//! takes input on: on Windows a pen's first stroke waited there for the
//! variant with every kind, freezing the whole editor. So a preview's draw
//! never waits. Where its pipeline is not built, it draws with the variant
//! with no annotation, leaving its annotations out; where that is not built
//! either, its canvas is not drawn. Either way the pipeline builds in the
//! background and the compositor notes that the frame stood in
//! ([`Compositor::take_stood_in`]), for its owner to draw it again once
//! nothing is awaited ([`Compositor::awaiting_pipelines`]). Anything else,
//! an export or a still, has one frame to get right and waits as before.
//!
//! The pipelines a preview takes are built ahead on a thread of their own,
//! as a preview starts ([`Compositor::compile_annotation_kinds_in_background`])
//! and, on mains power, from launch ([`Compositor::prepare_preview`]).

use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};

use screenwide_gpu::Gpu;

use super::super::canvas_features;
use super::super::canvas_features::ALL_FEATURES;
use super::super::canvas_pass::Variant as Drawn;
use super::super::canvas_variants::every_kind;
use super::super::Compositor;
use super::variant_choice::playback_kinds;
use super::{CanvasPipelines, Target, Variant};

/// The pipeline a canvas draw takes, none where a preview's has nothing built
/// for it yet, and whether it draws the whole frame rather than stand in.
pub(in super::super) type Picked = (Option<wgpu::RenderPipeline>, bool);

impl Compositor {
  /// Starts building, on a thread of its own, the canvas pipelines a preview
  /// on `gpu` draws with, so a preview started later finds them built.
  pub fn prepare_preview(gpu: &Arc<Gpu>) {
    super::shared(gpu).1.warm();
  }

  /// Whether a frame drawn since this was last asked stood in for a pipeline
  /// still being built, leaving its annotations or its canvas out.
  pub fn take_stood_in(&self) -> bool {
    self.stood_in.swap(false, Ordering::Relaxed)
  }

  /// Whether a pipeline a frame stood in for is still being built.
  pub fn awaiting_pipelines(&self) -> bool {
    self.canvas.awaiting()
  }

  /// The canvas pipeline `drawn` takes into `target`, none where a preview's
  /// draw has nothing built for it yet. A stand-in is noted for
  /// [`Self::take_stood_in`].
  pub(in super::super) fn canvas_pipeline(
    &self,
    target: Target,
    drawn: Drawn,
  ) -> Option<wgpu::RenderPipeline> {
    // An export holds the variant with every kind, and waits for it.
    let stand_in = self.preview.load(Ordering::Relaxed) && !drawn.every;
    let (kinds, every, features) = (drawn.kinds, drawn.every, drawn.features);
    let (pipeline, whole) = self.canvas.get(target, kinds, every, features, stand_in);
    if !whole {
      self.stood_in.store(true, Ordering::Relaxed);
    }
    pipeline
  }
}

impl CanvasPipelines {
  /// The variant with every kind for `target`. With `stand_in`, where it is
  /// not built yet, the variant with no annotation while it builds, or
  /// nothing where that is not built either.
  pub(super) fn every_kind_or_stand_in(&self, target: Target, stand_in: bool) -> Picked {
    let every = self.variant(every_kind(), ALL_FEATURES);
    if let Some(pipeline) = self.built(&every, target, stand_in) {
      return (Some(pipeline), true);
    }
    let none = self.variant(0, ALL_FEATURES);
    (self.built(&none, target, true), false)
  }

  /// `variant`'s pipeline for `target` where it is built. Otherwise, with
  /// `stand_in`, none while it builds in the background, which is noted as
  /// awaited; without, it is built here.
  pub(super) fn built(
    &self,
    variant: &Arc<Variant>,
    target: Target,
    stand_in: bool,
  ) -> Option<wgpu::RenderPipeline> {
    if let Some(pipeline) = variant.pipelines[target as usize].get() {
      return Some(pipeline.clone());
    }
    if !stand_in {
      return Some(variant.pipeline(&self.device, target).clone());
    }
    self.compile_in_background(variant, target);
    let mut awaited = self.awaited.lock().unwrap_or_else(PoisonError::into_inner);
    if !awaited
      .iter()
      .any(|(held, at)| Arc::ptr_eq(held, variant) && *at == target)
    {
      awaited.push((Arc::clone(variant), target));
    }
    None
  }

  /// Whether a pipeline a preview's draw stood in for is still being built.
  pub(super) fn awaiting(&self) -> bool {
    let mut awaited = self.awaited.lock().unwrap_or_else(PoisonError::into_inner);
    awaited.retain(|(variant, target)| variant.pipelines[*target as usize].get().is_none());
    !awaited.is_empty()
  }

  pub(super) fn compile_in_background(&self, variant: &Arc<Variant>, target: Target) {
    if variant.queued[target as usize].swap(true, Ordering::AcqRel) {
      return;
    }
    let (task, device) = (Arc::clone(variant), self.device.clone());
    let spawned = std::thread::Builder::new()
      .name("canvas-shader".to_owned())
      .spawn(move || {
        task.pipeline(&device, target);
      });
    if spawned.is_err() {
      // Without a thread, the draw that next asks compiles it instead.
      variant.queued[target as usize].store(false, Ordering::Release);
    }
  }

  /// Builds, on one thread of its own, the pipelines a preview's frames take,
  /// unless a thread is building them already: the variant with no
  /// annotation, which most of its frames draw with, then the one with every
  /// kind, which draws any frame whose own variant is still compiling, and
  /// every annotated frame on Windows. A preview places its canvas, so each
  /// is drawn as a layer, which comes first, then as what the annotations
  /// under a blurring spotlight add, then onto a whole canvas, as exports
  /// and stills draw. Where frames are drawn slim (macOS), the two slim
  /// variants a preview leans on come last
  /// ([`Compositor::compile_annotation_kinds_in_background`]).
  pub(super) fn warm(self: &Arc<Self>) {
    if self.warming.swap(true, Ordering::AcqRel) {
      return;
    }
    let (none, every) = (
      self.variant(0, ALL_FEATURES),
      self.variant(every_kind(), ALL_FEATURES),
    );
    let mut warm = vec![
      (Arc::clone(&none), Target::Layer),
      (Arc::clone(&every), Target::Layer),
      (Arc::clone(&every), Target::Delta),
      (none, Target::Canvas),
      (every, Target::Canvas),
    ];
    if cfg!(target_os = "macos") {
      let plain = self.variant(0, canvas_features::ALL_BUT_FOCUS);
      let annotated = self.variant(playback_kinds(), canvas_features::ALL_BUT_FOCUS);
      // A spotlight's blur is drawn into its own.
      warm.extend([
        (Arc::clone(&plain), Target::Layer),
        (plain, Target::Canvas),
        (Arc::clone(&annotated), Target::Layer),
        (Arc::clone(&annotated), Target::Delta),
        (annotated, Target::Canvas),
      ]);
    }
    let canvas = Arc::clone(self);
    let spawned = std::thread::Builder::new()
      .name("canvas-shader-warm".to_owned())
      .spawn(move || {
        for (variant, target) in warm {
          variant.pipeline(&canvas.device, target);
        }
        canvas.warming.store(false, Ordering::Release);
      });
    if spawned.is_err() {
      self.warming.store(false, Ordering::Release);
    }
  }
}
