// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! Who said what: the microphone is the note taker, unless it heard others
//! in the room with them. In each source, a stretch runs on across a change
//! of voice when the next speaker answers quickly, so once the speaker model
//! has told the voices apart each word goes to the voice heard most while it
//! was said, and a line is shared out where the voice changes. Voices on the
//! call and in the room are numbered together, in the order they first speak
//! in the notes, so no two share a number. Until the call ends and the model
//! has run, the microphone is the note taker and the call the others,
//! together.

use screenwide_speech::runner::notes::{NoteLine, NoteSource, SpeakerTurn};

/// Who said something.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Who {
  /// The person taking the notes.
  Me,
  /// Everyone else, before their voices are told apart.
  Others,
  /// One of the others, numbered from 1.
  Speaker(u32),
}

/// When each voice spoke, once the speaker model has run: on the call, and
/// in the room, where the microphone heard more than the note taker.
#[derive(Debug, Default)]
pub struct Told {
  pub call: Vec<SpeakerTurn>,
  pub room: Vec<SpeakerTurn>,
}

/// A voice the speaker model told apart: where it was heard, and its number
/// there.
pub type Voice = (NoteSource, u32);

/// What was said, in order, each run of it with who said it, and the voice
/// for each speaker number from 1.
#[derive(Debug, Default)]
pub struct Attributed {
  pub said: Vec<(Who, String)>,
  pub voices: Vec<Voice>,
}

/// Who said what in `lines`, the voices told apart by `told` once the
/// speaker model has run.
pub fn attributed(lines: &[&NoteLine], told: Option<&Told>) -> Attributed {
  let mut numbered: Vec<Voice> = Vec::new();
  let mut said = Vec::new();
  for line in lines {
    let turns = match (line.source, told) {
      (NoteSource::Microphone, Some(told)) if !told.room.is_empty() => &told.room,
      (NoteSource::Microphone, _) => {
        said.push((Who::Me, line.text.clone()));
        continue;
      }
      (NoteSource::System, None) => {
        said.push((Who::Others, line.text.clone()));
        continue;
      }
      (NoteSource::System, Some(told)) => &told.call,
    };
    let mut number = |span| match voice(span, turns) {
      Some(voice) => {
        let heard = (line.source, voice);
        let at = numbered
          .iter()
          .position(|&known| known == heard)
          .unwrap_or_else(|| {
            numbered.push(heard);
            numbered.len() - 1
          });
        Who::Speaker(u32::try_from(at).unwrap_or(0) + 1)
      }
      None => Who::Others,
    };
    if line.words.is_empty() {
      said.push((number((line.start_ms, line.end_ms)), line.text.clone()));
      continue;
    }
    let mut runs: Vec<(Who, String)> = Vec::new();
    for word in &line.words {
      let who = number((word.start_ms, word.end_ms));
      match runs.last_mut() {
        Some((speaking, text)) if *speaking == who => {
          text.push(' ');
          text.push_str(&word.text);
        }
        _ => runs.push((who, word.text.clone())),
      }
    }
    said.extend(runs);
  }
  Attributed {
    said,
    voices: numbered,
  }
}

/// The voice heard most during `(start_ms, end_ms)`, or the nearest where
/// none was heard during it.
fn voice((start_ms, end_ms): (u64, u64), turns: &[SpeakerTurn]) -> Option<u32> {
  let mut heard: Vec<(u32, u64)> = Vec::new();
  for turn in turns {
    let overlap = turn
      .end_ms
      .min(end_ms)
      .saturating_sub(turn.start_ms.max(start_ms));
    if overlap == 0 {
      continue;
    }
    match heard.iter_mut().find(|(voice, _)| *voice == turn.speaker) {
      Some((_, total)) => *total += overlap,
      None => heard.push((turn.speaker, overlap)),
    }
  }
  let most = heard
    .iter()
    .max_by_key(|(_, total)| *total)
    .map(|(voice, _)| *voice);
  most.or_else(|| {
    turns
      .iter()
      .min_by_key(|turn| {
        turn
          .start_ms
          .saturating_sub(end_ms)
          .max(start_ms.saturating_sub(turn.end_ms))
      })
      .map(|turn| turn.speaker)
  })
}

#[cfg(test)]
mod tests {
  use screenwide_speech::runner::notes::{NoteLine, NoteSource, NoteWord, SpeakerTurn};

  use super::{attributed, Told, Who};

  fn turn(start_ms: u64, end_ms: u64, speaker: u32) -> SpeakerTurn {
    SpeakerTurn {
      start_ms,
      end_ms,
      speaker,
    }
  }

  fn word(text: &str, start_ms: u64) -> NoteWord {
    NoteWord {
      text: text.to_owned(),
      start_ms,
      end_ms: start_ms + 300,
    }
  }

  #[test]
  fn a_line_two_voices_spoke_in_is_shared_out_between_them() {
    let others = NoteLine {
      source: NoteSource::System,
      start_ms: 0,
      end_ms: 2_000,
      text: "Ready next week. Docs aren't.".to_owned(),
      words: vec![
        word("Ready", 0),
        word("next", 300),
        word("week.", 600),
        word("Docs", 1_200),
        word("aren't.", 1_500),
      ],
    };
    let me = NoteLine {
      source: NoteSource::Microphone,
      start_ms: 2_500,
      end_ms: 3_500,
      text: "Who takes them?".to_owned(),
      words: Vec::new(),
    };
    let lines = [&others, &me];
    let told = Told {
      call: vec![turn(0, 1_000, 4), turn(1_100, 2_000, 2)],
      room: Vec::new(),
    };
    let attributed_to = attributed(&lines, Some(&told));
    assert_eq!(
      attributed_to.said,
      [
        (Who::Speaker(1), "Ready next week.".to_owned()),
        (Who::Speaker(2), "Docs aren't.".to_owned()),
        (Who::Me, "Who takes them?".to_owned()),
      ]
    );
    assert_eq!(
      attributed_to.voices,
      [(NoteSource::System, 4), (NoteSource::System, 2)]
    );
    assert_eq!(attributed(&lines, None).said[0].0, Who::Others);
  }

  #[test]
  fn people_in_the_room_are_numbered_with_the_call_and_never_as_one_of_it() {
    let call = NoteLine {
      source: NoteSource::System,
      start_ms: 0,
      end_ms: 1_000,
      text: "Can you hear me?".to_owned(),
      words: vec![
        word("Can", 0),
        word("you", 300),
        word("hear", 500),
        word("me?", 700),
      ],
    };
    let room = NoteLine {
      source: NoteSource::Microphone,
      start_ms: 1_500,
      end_ms: 3_500,
      text: "Yes we can. Loud and clear.".to_owned(),
      words: vec![
        word("Yes", 1_500),
        word("we", 1_800),
        word("can.", 2_100),
        word("Loud", 2_700),
        word("and", 3_000),
        word("clear.", 3_200),
      ],
    };
    // The speaker model numbers each source's voices from 0 on its own.
    let told = Told {
      call: vec![turn(0, 1_000, 0)],
      room: vec![turn(1_500, 2_500, 0), turn(2_600, 3_600, 1)],
    };
    let attributed_to = attributed(&[&call, &room], Some(&told));
    assert_eq!(
      attributed_to.said,
      [
        (Who::Speaker(1), "Can you hear me?".to_owned()),
        (Who::Speaker(2), "Yes we can.".to_owned()),
        (Who::Speaker(3), "Loud and clear.".to_owned()),
      ]
    );
    assert_eq!(
      attributed_to.voices,
      [
        (NoteSource::System, 0),
        (NoteSource::Microphone, 0),
        (NoteSource::Microphone, 1)
      ]
    );
  }
}
