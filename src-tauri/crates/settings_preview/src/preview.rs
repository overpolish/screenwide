// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! One open preview: its place in the window, and the thread drawing it.

use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

use screenwide_compositor::compositor::Compositor;
use screenwide_gpu::surface::Surface;
use screenwide_imaging::CapturedImage;

use crate::host::{Host, HostWindow, Stacking};
use crate::placement::PreviewPlacement;
use crate::scene::driver::SceneDriver;
use crate::scene::{PreviewScene, SceneRenderer};
use crate::worker::{self, Message, Renderer};

/// Called once a preview has shown what it draws.
pub type Ready = Box<dyn FnOnce() + Send>;

pub struct Preview {
  host: Option<Host>,
  messages: Sender<Message>,
  worker: Option<JoinHandle<()>>,
  placed: Option<PreviewPlacement>,
}

impl Preview {
  /// Opens a preview in `window`, hidden until placed, drawn on a thread of
  /// its own by what `renderer` makes of its surface there. `ready` is
  /// called from that thread once it has shown what it draws.
  pub fn open<F>(
    window: &HostWindow,
    stacking: Stacking,
    ready: Ready,
    renderer: F,
  ) -> Result<Self, String>
  where
    F: FnOnce(Surface) -> Result<Box<dyn Renderer>, String> + Send + 'static,
  {
    let (host, surface) = Host::open(window, stacking)?;
    let (messages, receiver) = mpsc::channel();
    let worker = std::thread::Builder::new()
      .name("settings-preview".to_owned())
      .spawn(move || match renderer(surface) {
        Ok(renderer) => worker::run(renderer, &receiver, ready),
        Err(error) => eprintln!("A settings preview could not start: {error}"),
      })
      .map_err(|error| error.to_string())?;
    Ok(Self {
      host: Some(host),
      messages,
      worker: Some(worker),
      placed: None,
    })
  }

  /// Opens a recording `scene` of `pictures`, the first `points` in size,
  /// over the page in `window`.
  pub fn open_recording(
    window: &HostWindow,
    scene: PreviewScene,
    pictures: Vec<CapturedImage>,
    points: (f64, f64),
    ready: Ready,
  ) -> Result<Self, String> {
    let gpu = screenwide_gpu::shared(screenwide_gpu::Workload::Light)?;
    let compositor = Compositor::new(&gpu)?;
    compositor.draw_generators_at_half_resolution();
    let renderer = SceneRenderer::new(compositor, scene, pictures, points)?;
    Self::open(window, Stacking::Above, ready, move |surface| {
      Ok(Box::new(SceneDriver::new(renderer, surface)?) as Box<dyn Renderer>)
    })
  }

  /// Opens the device previews draw on and builds, on a thread of its own,
  /// the pipelines a recording's preview composes with, so a window opened
  /// later draws its previews without first waiting seconds for the
  /// graphics driver to build them.
  pub fn prepare() -> Result<(), String> {
    let gpu = screenwide_gpu::shared(screenwide_gpu::Workload::Light)?;
    Compositor::prepare_preview(&gpu);
    // Each compositor builds its passes' pipelines as it is made; the system
    // keeps them once built, so the next one is made at once.
    std::thread::Builder::new()
      .name("settings-preview-prepare".to_owned())
      .spawn(move || prepare_passes(&gpu))
      .map(drop)
      .map_err(|error| error.to_string())
  }

  /// Moves, clips, rounds, shows or hides the preview. The thread drawing
  /// it hears of a new size on screen, and of being shown or hidden.
  pub fn place(&mut self, placement: PreviewPlacement) {
    if let Some(host) = &self.host {
      host.place(placement);
    }
    let previous = self.placed.replace(placement);
    let pixels = placement.picture_pixels();
    if previous.map(|previous| previous.picture_pixels()) != Some(pixels) {
      self.send(Message::Resize(pixels));
    }
    if previous.map(|previous| previous.visible) != Some(placement.visible) {
      self.send(Message::Visible(placement.visible));
    }
  }

  pub fn send(&self, message: Message) {
    // A thread that has stopped has nothing left to draw.
    let _ = self.messages.send(message);
  }

  /// Takes the preview off screen now and lets it go on a thread of its
  /// own. Letting go waits for its thread to stop, which may be part way
  /// through seconds of building pipelines, and the caller, such as a
  /// command on the main thread, must not wait for that.
  pub fn close(mut self) {
    if let Some(placed) = self.placed {
      self.place(PreviewPlacement {
        visible: false,
        ..placed
      });
    }
    let _ = std::thread::Builder::new()
      .name("settings-preview-close".to_owned())
      .spawn(move || drop(self));
  }
}

impl Drop for Preview {
  /// The thread draws into the host's layer, so it stops before the layer
  /// goes.
  fn drop(&mut self) {
    self.send(Message::Stop);
    if let Some(worker) = self.worker.take() {
      let _ = worker.join();
    }
    drop(self.host.take());
  }
}

fn prepare_passes(gpu: &Arc<screenwide_gpu::Gpu>) {
  if let Err(error) = Compositor::new(gpu) {
    eprintln!("The settings previews' compositor could not be prepared: {error}");
  }
  crate::scene::edge_fill::EdgeFill::new(&gpu.device);
}
