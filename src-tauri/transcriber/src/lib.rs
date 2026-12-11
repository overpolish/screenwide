// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the app and the transcriber say to each other: one JSON object per
//! line, a [`Request`] on the helper's standard input and a [`Reply`] for it
//! on its standard output. The helper runs requests in the order they come
//! and exits when its input closes, so the app owns how long it lives.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

mod compiled;
mod text;
pub use compiled::compiled_model_prefix;
pub use text::TextLine;

/// Audio is handed over as a file of 32-bit float samples in native byte
/// order, mono, at this rate: what the engine takes, so the helper needs no
/// decoder of its own and the app's FFmpeg does the converting.
pub const SAMPLE_RATE: u32 = 16_000;

/// The rate a voice is cleaned at: the speech enhancer's own, which keeps the
/// full range a microphone records.
pub const CLEAN_SAMPLE_RATE: u32 = 48_000;

/// The rate music is separated at: the separation model's own. Audio for it
/// is stereo, the two sides interleaved, unlike every other job's.
pub const SEPARATE_SAMPLE_RATE: u32 = 44_100;

/// How many frames the separation model hears at once: 8 s. Chunks follow
/// each other from the start of the audio without overlapping, so a stretch
/// of audio separated on its own from a multiple of this comes out as it
/// does from the whole.
pub const SEPARATE_CHUNK: usize = 352_800;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
  /// Echoed in the reply.
  pub id: u64,
  #[serde(flatten)]
  pub job: Job,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
  rename_all = "camelCase",
  rename_all_fields = "camelCase",
  tag = "type"
)]
pub enum Job {
  /// Speech written out as text, answered with [`Reply::Done`].
  Transcribe {
    /// The model file to transcribe with.
    model: PathBuf,
    /// What the transcript names the model as.
    model_id: String,
    /// The samples, as [`SAMPLE_RATE`] describes.
    audio: PathBuf,
    /// A language code such as `en`, or nothing to detect it.
    language: Option<String>,
    /// Names and terms to lean towards the spellings of.
    #[serde(default)]
    words: Vec<String>,
    /// The stretches of `audio` to transcribe, as `[start, end)` in samples
    /// at [`SAMPLE_RATE`], sorted and apart. Empty means all of it.
    #[serde(default)]
    stretches: Vec<[u64; 2]>,
  },
  /// How likely each moment of the audio is to be speech, answered with
  /// [`Reply::Speech`].
  DetectSpeech {
    /// The voice activity model file.
    model: PathBuf,
    /// The samples, as [`SAMPLE_RATE`] describes.
    audio: PathBuf,
  },
  /// The voice in the audio with everything else taken out, answered with
  /// [`Reply::Cleaned`] once it is written.
  CleanSpeech {
    /// The samples, as [`SAMPLE_RATE`] describes but at
    /// [`CLEAN_SAMPLE_RATE`].
    audio: PathBuf,
    /// Where the cleaned samples go, in the same form, lined up with the
    /// samples in and as long.
    output: PathBuf,
  },
  /// The voice in the audio restored, answered with [`Reply::Restored`]
  /// once it is written. What a job stopped part-way left in `output` is
  /// kept, and the job goes on from there.
  RestoreSpeech {
    /// The model that restores the voice at [`SAMPLE_RATE`].
    restorer: PathBuf,
    /// The model that adds the band above it, at [`CLEAN_SAMPLE_RATE`].
    widener: PathBuf,
    /// The samples, as [`SAMPLE_RATE`] describes.
    audio: PathBuf,
    /// Where the restored samples go, in the same form but at
    /// [`CLEAN_SAMPLE_RATE`], lined up with the samples in.
    output: PathBuf,
    /// The stretches to restore, as `[start, end)` in samples at
    /// [`SAMPLE_RATE`], sorted and apart. Everything else comes out silent.
    stretches: Vec<[u64; 2]>,
  },
  /// The singing in the audio, apart from the music, answered with
  /// [`Reply::Separated`] once it is written.
  SeparateVocals {
    /// The separation model file.
    model: PathBuf,
    /// The samples, as [`SEPARATE_SAMPLE_RATE`] describes.
    audio: PathBuf,
    /// Where the singing goes, in the same form, lined up with the samples
    /// in and as long. Whole chunks it holds already are kept and carried
    /// on from.
    output: PathBuf,
  },
  /// The person in a camera recording told apart from the room behind them,
  /// one chunk of the camera at a time, in the order given: each chunk is
  /// told with [`Reply::ChunkMatted`] once its matte is written, and the job
  /// answered with [`Reply::Matted`] once every chunk's is. The helper
  /// decodes and encodes the video with the app's FFmpeg, so no frame passes
  /// through the protocol.
  MatteCamera {
    /// The video matting model file.
    model: PathBuf,
    /// The FFmpeg program to decode and encode with.
    ffmpeg: PathBuf,
    /// The camera recording.
    camera: PathBuf,
    /// The matte's size in pixels: the camera's, or smaller, as the app
    /// asks; the matte is stretched over the camera when drawn.
    width: u32,
    height: u32,
    /// About how many frames the chunks hold together, for the progress
    /// told.
    frames: u64,
    /// The steady rate the matte's frames are written at, one for each frame
    /// of the camera in turn, whatever the camera's own timing.
    frames_per_second: u32,
    chunks: Vec<MatteChunk>,
  },
  /// Objects clicked in one frame of the camera followed through the whole
  /// recording: forwards to the end, told with [`Reply::Halfway`] once
  /// those masks are written, then backwards to the start, answered with
  /// [`Reply::Tracked`].
  FollowObjects {
    /// The object following model's files, in the catalogue's order.
    model: Vec<PathBuf>,
    ffmpeg: PathBuf,
    camera: PathBuf,
    /// The camera's [`MatteTimings`], which number its frames.
    timings: PathBuf,
    /// The frame clicked, by its place in the timings.
    frame: u64,
    objects: Vec<ClickedObject>,
  },
  /// The matte with objects added to the person or taken away, answered
  /// with [`Reply::Composed`] once it is written.
  ComposeMatte {
    ffmpeg: PathBuf,
    /// The camera recording, whose frames guide the objects' edges.
    camera: PathBuf,
    /// The matte as made, and its size and length in frames.
    matte: PathBuf,
    width: u32,
    height: u32,
    frames: u64,
    frames_per_second: u32,
    picks: Vec<PickedMask>,
    /// Where the matte with the objects in goes, in the matte's form.
    output: PathBuf,
  },
  /// Where the face is in a camera recording, a few times a second, written
  /// to `output` as [`FaceTrack`] and answered with [`Reply::FacesFound`].
  FindFaces {
    /// The face detection model file.
    model: PathBuf,
    ffmpeg: PathBuf,
    camera: PathBuf,
    /// The camera picture's size in pixels.
    width: u32,
    height: u32,
    /// About how long the camera runs, for the progress told.
    duration_ms: u64,
    output: PathBuf,
  },
  /// Loads the text reading models for the [`Job::ReadText`] jobs that
  /// follow, answered with [`Reply::TextReaderLoaded`]. Loaded once for a
  /// run of reads, as loading takes longer than a read.
  LoadTextReader {
    /// The text detection model file.
    detection: PathBuf,
    /// The text recognition model file.
    recognition: PathBuf,
    /// The recognition model's configuration, which holds its characters.
    dictionary: PathBuf,
  },
  /// The text in a picture, answered with [`Reply::TextRead`]. The picture
  /// is a file of its pixels, red, green, blue and alpha a byte each, row by
  /// row from the top.
  ReadText {
    image: PathBuf,
    width: u32,
    height: u32,
  },
  /// A picture drawn four times as large by the upscaling model, answered
  /// with [`Reply::Upscaled`] once it is written. Both pictures are files of
  /// their pixels, red, green, blue and alpha a byte each, row by row from
  /// the top, as [`Job::ReadText`]'s is; transparency is kept.
  Upscale {
    model: PathBuf,
    image: PathBuf,
    width: u32,
    height: u32,
    /// Where the picture four times as wide and as high goes.
    output: PathBuf,
  },
  /// What in each of `texts` may be private, such as a person's name or a
  /// client's, an address or a phone number, answered with
  /// [`Reply::SensitiveFound`]. The model stays loaded for the jobs after.
  FindSensitive {
    /// The GLiNER entity model.
    model: PathBuf,
    /// Its tokenizer, as a Hugging Face `tokenizer.json`.
    tokenizer: PathBuf,
    texts: Vec<String>,
  },
  /// Starts a dictation with the streaming model at `model`, answered with
  /// [`Reply::Dictated`] once it listens. Until [`Job::FinishDictation`] the
  /// dictation takes the helper over: [`Job::FeedDictation`] and
  /// [`Job::FinishDictation`] are the only jobs it answers.
  BeginDictation {
    model: PathBuf,
    /// Names and terms to write where the audio fits them better than
    /// what was heard, in order of priority.
    #[serde(default)]
    words: Vec<String>,
  },
  /// Starts a dictation that writes each stretch of speech once a pause ends
  /// it, with the model at `model`, which need not stream, finding the
  /// pauses with the voice activity model at `vad`. Answered and followed as
  /// [`Job::BeginDictation`] is; each word's time is its stretch's, so a
  /// command said on its own between pauses can be told apart.
  BeginDictationAtPauses {
    model: PathBuf,
    vad: PathBuf,
    /// A language code such as `fr`, or nothing to detect it.
    language: Option<String>,
    #[serde(default)]
    words: Vec<String>,
  },
  /// Starts a dictation that streams with the model at `model`, so words
  /// appear as they are spoken, and writes each stretch of speech again once
  /// a pause ends it with the model at `rewriter`, which hears the whole
  /// stretch, the words after each word included, and so mishears fewer;
  /// its text takes the streamed words' place. The pauses are found with the
  /// voice activity model at `vad`. Answered and followed as
  /// [`Job::BeginDictation`] is.
  BeginDictationRewritten {
    model: PathBuf,
    rewriter: PathBuf,
    vad: PathBuf,
    /// A language code such as `en`, or nothing to detect it.
    language: Option<String>,
    #[serde(default)]
    words: Vec<String>,
  },
  /// The next samples of the dictation, at [`SAMPLE_RATE`] as 16-bit PCM,
  /// which keeps each line short. Answered with [`Reply::Dictated`] with the
  /// text heard so far.
  FeedDictation { samples: Vec<i16> },
  /// The dictation's speech has ended: answered with [`Reply::Dictated`] with
  /// the final text, after which the helper takes other jobs again.
  FinishDictation,
  /// Dictated text corrected by the language model at `model`, told what to
  /// do by `instructions`, answered with [`Reply::Corrected`]. Only the
  /// cleanup helper answers it.
  CorrectText {
    model: PathBuf,
    instructions: String,
    text: String,
  },
  /// Starts taking notes: the microphone and the computer's audio, each
  /// written a stretch at a time once a pause ends it, with the model at
  /// `model`, finding the pauses with the voice activity model at `vad`, in
  /// `language`, or detecting it. Answered with [`Reply::Noted`] once it
  /// listens. Until [`Job::FinishNotes`] the notes take the helper over:
  /// [`Job::FeedNotes`] and [`Job::FinishNotes`] are the only jobs they
  /// answer.
  BeginNotes {
    model: PathBuf,
    vad: PathBuf,
    /// The speaker model, which tells the voices in the computer's audio
    /// apart once the notes finish.
    speakers: PathBuf,
    /// The voice model, whose fingerprints join the voices of a call with
    /// more of them than the speaker model has room for.
    voices: PathBuf,
    language: Option<String>,
    #[serde(default)]
    words: Vec<String>,
  },
  /// The next samples of one source, at [`SAMPLE_RATE`] as 16-bit PCM,
  /// starting `at_ms` after the notes began: a source that stops sending in
  /// a silence picks up at its time again. Answered with [`Reply::Noted`]
  /// with the lines written since the last answer.
  FeedNotes {
    source: NoteSource,
    at_ms: u64,
    samples: Vec<i16>,
  },
  /// The call has ended: answered with [`Reply::NotesFinished`], after which
  /// the helper takes other jobs again.
  FinishNotes,
}

/// When each camera frame the matte was made from shows: frame `n` of the
/// matte, at `n / frames_per_second` in its own file, is the matte of the
/// camera frame showing from `frames_ms[n]`.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatteTimings {
  pub format: u32,
  pub frames_per_second: u32,
  pub frames_ms: Vec<f64>,
}

impl MatteTimings {
  /// Changes whenever a matte made before would be read wrongly now.
  pub const FORMAT: u32 = 5;
}

/// Where the face is in a camera recording: each frame looked at, by the
/// camera time it shows from in milliseconds, with the face found there as
/// its centre across and down and its height, each a share of the picture's,
/// or nothing where none was found. `aspect` is the picture's width to its
/// height.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceTrack {
  pub format: u32,
  pub aspect: f64,
  pub duration_ms: f64,
  pub frames: Vec<(f64, Option<[f32; 3]>)>,
}

impl FaceTrack {
  /// Changes whenever a track found before would be read wrongly now.
  pub const FORMAT: u32 = 1;
}

/// One stretch of the camera to matte, the frames showing from `start_ms`
/// up to but not including `end_ms`, in camera time, and where its matte
/// goes: how much of each pixel is the person, as the brightness of an
/// H.264 video every platform decodes, beside the [`MatteTimings`] that line
/// its frames up with the camera's. Both are written whole or not at all.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatteChunk {
  pub start_ms: u64,
  pub end_ms: u64,
  pub matte: PathBuf,
  pub timings: PathBuf,
}

/// An object clicked, and where its masks go, each a grey H.264 video with a frame for each camera frame it
/// covers, in turn: from the clicked frame to the end, and from the start
/// to the clicked frame.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickedObject {
  /// Where it was clicked, 0 to 1 across and down the frame: one point, or
  /// several along a line painted over it.
  pub points: Vec<[f32; 2]>,
  pub after: PathBuf,
  pub before: PathBuf,
}

/// An object's masks as [`Job::FollowObjects`] wrote them: frame `n` is the
/// mask of camera frame `first + n`.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedMask {
  pub path: PathBuf,
  /// Whether the object is added to the person, or taken away.
  pub keep: bool,
  pub first: u64,
  /// The frame the object was clicked in, where its mask is surest.
  pub clicked: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
  rename_all = "camelCase",
  rename_all_fields = "camelCase",
  tag = "type"
)]
pub enum Reply {
  Done {
    id: u64,
    transcript: Transcript,
  },
  Speech {
    id: u64,
    speech: Speech,
  },
  /// The voice is written; `gain` lifts it back to its recorded loudness.
  Cleaned {
    id: u64,
    gain: f32,
  },
  /// The restored voice is written.
  Restored {
    id: u64,
  },
  /// The singing is written.
  Separated {
    id: u64,
  },
  /// The camera's matte is written: every chunk's.
  Matted {
    id: u64,
  },
  /// The matte of chunk `index`, in the order asked, is written. Sent before
  /// the reply that ends the job.
  ChunkMatted {
    id: u64,
    index: usize,
  },
  /// The objects' masks after the clicked frame are written, those before
  /// it to come. Sent before the reply that ends the job.
  Halfway {
    id: u64,
  },
  /// An object's masks are written.
  Tracked {
    id: u64,
  },
  /// The matte with the objects in is written.
  Composed {
    id: u64,
  },
  /// The camera's face track is written.
  FacesFound {
    id: u64,
  },
  /// The text reading models are loaded.
  TextReaderLoaded {
    id: u64,
  },
  /// The lines read in the picture, in reading order.
  TextRead {
    id: u64,
    lines: Vec<TextLine>,
  },
  /// The upscaled picture is written.
  Upscaled {
    id: u64,
  },
  /// What may be private in each text asked about, in the same order.
  SensitiveFound {
    id: u64,
    found: Vec<Vec<SensitiveSpan>>,
  },
  /// What the dictation has heard so far, or all of it in answer to
  /// [`Job::FinishDictation`].
  Dictated {
    id: u64,
    text: DictatedText,
  },
  /// The lines of notes written since the last answer.
  Noted {
    id: u64,
    lines: Vec<NoteLine>,
  },
  /// The notes' last lines, in answer to [`Job::FinishNotes`], when each
  /// voice in the computer's audio spoke over the whole call, when each
  /// voice the microphone heard spoke where it heard more than one, and a
  /// clip of each voice to tell who it is by.
  NotesFinished {
    id: u64,
    lines: Vec<NoteLine>,
    turns: Vec<SpeakerTurn>,
    /// None where the microphone heard one voice, the note taker's.
    #[serde(default)]
    microphone_turns: Vec<SpeakerTurn>,
    #[serde(default)]
    voices: Vec<VoiceClip>,
  },
  /// Text corrected, in answer to [`Job::CorrectText`].
  Corrected {
    id: u64,
    text: String,
  },
  /// How far a long job has got, 0 to 1. Sent any number of times before the
  /// reply that ends the job, which every other kind is.
  Progress {
    id: u64,
    fraction: f32,
  },
  Failed {
    id: u64,
    message: String,
  },
}

/// A dictation's text, split where it may still change: `settled` is what
/// has been heard, and `unsettled` follows it, rewritten as more is heard.
/// A listed word heard in the last couple of seconds may still rewrite the
/// end of `settled`. Both are empty when the dictation has only just begun.
/// `words` are the same text word by word, with when each was said, for
/// telling a command said on its own from the same words in a sentence.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictatedText {
  pub settled: String,
  pub unsettled: String,
  #[serde(default)]
  pub words: Vec<DictatedWord>,
  /// How much of the dictation has been heard, in milliseconds, so a word
  /// can be told to have silence after it before another is said.
  #[serde(default)]
  pub heard_ms: u64,
  /// Nothing more will be heard: the last word has silence after it.
  #[serde(default)]
  pub finished: bool,
  /// Each word is written only once the pause after it is heard, as a
  /// dictation at pauses writes them: the last word has silence after it
  /// however little has been heard since.
  #[serde(default)]
  pub paused_after: bool,
}

/// Where a line of notes was heard.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoteSource {
  /// The person taking the notes, and whoever is in the room with them.
  Microphone,
  /// Everyone else on the call.
  #[default]
  System,
}

/// A stretch of speech written out, and when it was said, in milliseconds
/// from the notes' start.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteLine {
  pub source: NoteSource,
  pub start_ms: u64,
  pub end_ms: u64,
  pub text: String,
  /// The words with when each was said, so a stretch two voices spoke in
  /// can be shared out between them.
  #[serde(default)]
  pub words: Vec<NoteWord>,
}

/// A word of the notes, and when it was said, in milliseconds from the
/// notes' start.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteWord {
  pub text: String,
  pub start_ms: u64,
  pub end_ms: u64,
}

/// When one of the voices in a source spoke, `speaker` being the speaker
/// model's number for that voice in that source.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerTurn {
  pub start_ms: u64,
  pub end_ms: u64,
  pub speaker: u32,
}

/// A few seconds of one voice, alone where it ever speaks alone for a
/// second, at [`SAMPLE_RATE`] as 16-bit PCM, `speaker` being the speaker
/// model's number for it in `source`.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceClip {
  pub speaker: u32,
  pub samples: Vec<i16>,
  #[serde(default)]
  pub source: NoteSource,
}

/// Something in a text that may be private, as `[start, end)` in UTF-16
/// code units, the way the page that shows the text counts them.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SensitiveSpan {
  pub start: usize,
  pub end: usize,
  pub kind: SensitiveKind,
}

/// What a [`SensitiveSpan`] is.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SensitiveKind {
  /// A person's name.
  Name,
  /// An organisation's name, such as a client's.
  Company,
  Address,
  Email,
  Phone,
  /// A bank account number or sort code.
  Account,
  /// A payment card's number.
  Card,
  Link,
  // The rest are said in words the notes find by a list, not by the model:
  // the kinds of personal information the law treats as special.
  /// A health condition, a pregnancy, treatment or medication.
  Health,
  Religion,
  /// Sexuality or gender identity.
  Sexuality,
  Ethnicity,
  /// Political views or a party voted for.
  Politics,
  /// Trade union membership.
  Union,
}

/// A word heard in a dictation, with its punctuation, and when it was said
/// in milliseconds from the dictation's start.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictatedWord {
  pub text: String,
  pub start_ms: u64,
  pub end_ms: u64,
  /// Within `settled`, so it will not change.
  pub settled: bool,
}

/// The chance that each window of the audio holds speech, 0 to 1, in order.
/// Each window is `window_samples` long at [`SAMPLE_RATE`]; the last may run
/// past the end of the audio.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Speech {
  pub probabilities: Vec<f32>,
  pub window_samples: u32,
}

/// Speech as text, with when each word was said. Times are milliseconds from
/// the start of the audio transcribed.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
  /// The language it was transcribed as, by code: the one asked for, or the
  /// one detected.
  pub language: String,
  pub model: String,
  /// Every segment's text, joined.
  pub text: String,
  pub segments: Vec<Segment>,
}

/// A stretch of speech the engine decoded in one go: roughly a sentence.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
  pub start_ms: u64,
  pub end_ms: u64,
  pub text: String,
  pub words: Vec<Word>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
  pub start_ms: u64,
  pub end_ms: u64,
  pub text: String,
  /// How sure the engine was of it, 0 to 1: low ones are worth a second
  /// look when the text is edited.
  pub probability: f32,
}
