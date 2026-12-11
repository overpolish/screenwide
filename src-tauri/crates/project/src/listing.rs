// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the browser shows of each project, read from its manifest alone,
//! and for notes from the start of their Markdown file.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use ts_rs::TS;

use super::{is_cancelled, read, ProjectKind, RecordingManifest, RecordingOrigin, EXTENSION};
use crate::PrimaryRecordingKind;

/// What a project holds, as the browser draws it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export, rename = "ProjectKind")]
pub enum SummaryKind {
  Audio,
  Camera,
  Notes,
  Script,
  Screen,
  Screenshot,
}

impl From<PrimaryRecordingKind> for SummaryKind {
  fn from(kind: PrimaryRecordingKind) -> Self {
    match kind {
      PrimaryRecordingKind::Audio => Self::Audio,
      PrimaryRecordingKind::Camera => Self::Camera,
      PrimaryRecordingKind::Screen => Self::Screen,
    }
  }
}

/// What a recording captured, for its card to show at a glance.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectTracks {
  pub camera: bool,
  pub microphone: bool,
  pub screen: bool,
  pub system_audio: bool,
}

impl From<&RecordingManifest> for ProjectTracks {
  fn from(recording: &RecordingManifest) -> Self {
    Self {
      // A camera recording's camera is its primary movie; a screen
      // recording's is the second one it names.
      camera: recording.primary_kind == PrimaryRecordingKind::Camera
        || recording.media.camera.is_some(),
      microphone: recording.has_microphone,
      screen: recording.primary_kind == PrimaryRecordingKind::Screen,
      system_audio: recording.has_system_audio,
    }
  }
}

/// A project as the browser lists it, read from its manifest alone, and for
/// notes from the start of their Markdown file.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectSummary {
  /// Whether the manifest could be read. A project on a drive that is not
  /// connected, or one that was moved away, is listed but cannot be opened.
  pub available: bool,
  /// When it goes on to the system Trash, for a project in Recently
  /// Deleted; None elsewhere.
  pub expires_ms: Option<u64>,
  pub duration_ms: Option<u64>,
  /// When the project was made, which is when it was recorded or the
  /// screenshot taken: its folder's creation time, as the manifest keeps no
  /// time of its own. None where the file system does not keep one.
  pub created_ms: Option<u64>,
  pub file: PathBuf,
  pub kind: Option<SummaryKind>,
  /// When the manifest last changed, which is when the project was last
  /// edited: what tells a cached picture or reading it is out of date, never
  /// shown.
  pub modified_ms: Option<u64>,
  /// Everything in the project's folder, in bytes: what keeping it costs.
  pub size_bytes: Option<u64>,
  /// Kept from the replay buffer rather than recorded start to stop.
  pub replay: bool,
  pub title: String,
  /// None for a screenshot, and for a project that could not be read.
  pub tracks: Option<ProjectTracks>,
  /// The start of a notes project's Markdown or a script's text, for its
  /// card to show what was said or will be; None for other kinds.
  pub opening: Option<String>,
  /// The speakers in a notes project's notes the microphone heard in the
  /// room with whoever took them, by name; none for other kinds.
  pub in_room: Vec<String>,
}

/// How much of a notes or script file its card is given, in bytes.
const OPENING_BYTES: usize = 1_200;

/// The start of the file `name` names in the project at `file`, cut at a
/// character's edge.
fn opening(file: &Path, name: &str) -> Option<String> {
  let mut text = std::fs::read_to_string(super::resolve(file, name).ok()?).ok()?;
  if text.len() > OPENING_BYTES {
    let mut end = OPENING_BYTES;
    while !text.is_char_boundary(end) {
      end -= 1;
    }
    text.truncate(end);
  }
  Some(text)
}

/// Milliseconds since the epoch, for a time the file system gave.
fn epoch_ms(time: std::io::Result<SystemTime>) -> Option<u64> {
  time
    .ok()
    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
    .and_then(|age| u64::try_from(age.as_millis()).ok())
}

pub fn summarize(file: &Path) -> ProjectSummary {
  let title = file
    .file_stem()
    .and_then(|stem| stem.to_str())
    .unwrap_or_default()
    .to_owned();
  let modified_ms = epoch_ms(std::fs::metadata(file).and_then(|metadata| metadata.modified()));
  // The folder, which the capture makes as it starts and which renaming or
  // moving keeps; the manifest is written again on every save.
  let created_ms = file
    .parent()
    .and_then(|root| epoch_ms(std::fs::metadata(root).and_then(|metadata| metadata.created())));
  match read(file) {
    Ok(manifest) => {
      let recording = manifest
        .recording
        .as_ref()
        .filter(|_| manifest.kind == ProjectKind::Recording);
      ProjectSummary {
        available: true,
        expires_ms: None,
        duration_ms: recording
          .and_then(|recording| recording.duration_ms)
          .or_else(|| manifest.notes.as_ref().and_then(|notes| notes.duration_ms)),
        created_ms,
        file: file.to_path_buf(),
        kind: match manifest.kind {
          ProjectKind::Recording => recording.map(|recording| recording.primary_kind.into()),
          ProjectKind::Screenshot => Some(SummaryKind::Screenshot),
          ProjectKind::Notes => Some(SummaryKind::Notes),
          ProjectKind::Script => Some(SummaryKind::Script),
        },
        modified_ms,
        size_bytes: file.parent().map(folder_size),
        replay: recording.is_some_and(|recording| recording.origin == RecordingOrigin::Replay),
        // A name given while it is open stands until its folder takes it.
        title: manifest.title.clone().unwrap_or(title),
        tracks: recording.map(ProjectTracks::from),
        opening: match manifest.kind {
          ProjectKind::Notes => manifest.notes.as_ref().map(|notes| &notes.file),
          ProjectKind::Script => manifest.script.as_ref().map(|script| &script.file),
          ProjectKind::Recording | ProjectKind::Screenshot => None,
        }
        .and_then(|name| opening(file, name)),
        in_room: manifest
          .notes
          .as_ref()
          .map(|notes| notes.in_room.clone())
          .unwrap_or_default(),
      }
    }
    Err(_) => ProjectSummary {
      available: false,
      expires_ms: None,
      duration_ms: None,
      created_ms,
      file: file.to_path_buf(),
      kind: None,
      modified_ms,
      size_bytes: None,
      replay: false,
      title,
      tracks: None,
      opening: None,
      in_room: Vec::new(),
    },
  }
}

/// The bytes of every file under `root`. Links are not followed, so a link
/// to something outside the project neither counts nor loops.
pub fn folder_size(root: &Path) -> u64 {
  let mut total = 0;
  let mut folders = vec![root.to_path_buf()];
  while let Some(folder) = folders.pop() {
    let Ok(entries) = std::fs::read_dir(&folder) else {
      continue;
    };
    for entry in entries.flatten() {
      let Ok(metadata) = entry.metadata() else {
        continue;
      };
      if metadata.is_dir() {
        folders.push(entry.path());
      } else if metadata.is_file() {
        total += metadata.len();
      }
    }
  }
  total
}

/// Every project directly inside `folder`, most recently made first.
pub fn in_folder(folder: &Path) -> Vec<ProjectSummary> {
  let Ok(entries) = std::fs::read_dir(folder) else {
    return Vec::new();
  };
  let mut projects: Vec<_> = entries
    .flatten()
    .map(|entry| entry.path())
    // Hidden folders, Recently Deleted's among them, hold no project here.
    .filter(|path| {
      path.is_dir()
        && !path
          .file_name()
          .is_some_and(|name| name.to_string_lossy().starts_with('.'))
    })
    .filter_map(|root| manifest_in(&root))
    .filter(|file| !is_cancelled(file))
    .map(|file| summarize(&file))
    .collect();
  projects.sort_by_key(|project| std::cmp::Reverse(project.created_ms));
  projects
}

/// A project folder's manifest: the one named after the folder, or, in a
/// folder renamed outside the app, whichever manifest it holds.
fn manifest_in(root: &Path) -> Option<PathBuf> {
  let name = root.file_name()?.to_str()?;
  let named = root.join(format!("{name}.{EXTENSION}"));
  if named.is_file() {
    return Some(named);
  }
  std::fs::read_dir(root)
    .ok()?
    .flatten()
    .map(|entry| entry.path())
    .find(|path| {
      path.is_file()
        && path
          .extension()
          .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
    })
}
