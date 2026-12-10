// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! A preview's draw never waits for a canvas pipeline to be built: it stands
//! in, and draws the whole frame once the pipeline is ready. An export waits
//! for its pipeline, since it has one frame to get right.

use std::time::{Duration, Instant};

use screenwide_annotations::AnnotationKind;

use super::super::canvas_features::ALL_FEATURES;
use super::super::canvas_variants::kind_bit;
use super::{CanvasPipelines, Target};

/// Pipelines of their own, so nothing another test built is ready here.
fn pipelines() -> CanvasPipelines {
  let gpu = screenwide_gpu::shared(screenwide_gpu::Workload::Heavy).expect("the shared GPU");
  CanvasPipelines::new(&gpu.device)
}

#[test]
#[cfg_attr(screenwide_no_gpu, ignore = "requires a hardware GPU")]
fn a_preview_stands_in_until_its_pipeline_is_built() {
  let canvas = pipelines();
  let arrow = kind_bit(AnnotationKind::Arrow);
  let (_, whole) = canvas.get(Target::Layer, arrow, false, ALL_FEATURES, true);
  assert!(!whole);
  assert!(canvas.awaiting());
  // Built afresh, which a new build's shaders are, the driver can take
  // minutes over it.
  let started = Instant::now();
  while canvas.awaiting() {
    assert!(started.elapsed() < Duration::from_secs(600), "never built");
    std::thread::sleep(Duration::from_millis(20));
  }
  let (pipeline, whole) = canvas.get(Target::Layer, arrow, false, ALL_FEATURES, true);
  assert!(whole && pipeline.is_some());
}

#[test]
#[cfg_attr(screenwide_no_gpu, ignore = "requires a hardware GPU")]
fn an_export_waits_for_its_pipeline() {
  let canvas = pipelines();
  let arrow = kind_bit(AnnotationKind::Arrow);
  let (pipeline, whole) = canvas.get(Target::Layer, arrow, true, ALL_FEATURES, false);
  assert!(whole && pipeline.is_some());
  assert!(!canvas.awaiting());
}
