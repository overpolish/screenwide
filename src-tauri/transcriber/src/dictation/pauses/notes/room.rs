// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

//! The voices the microphone heard, where it heard more than one: people in
//! the room with whoever took the notes. The call reaching the microphone is
//! taken out first (`bleed`), so its voices are not heard twice. A voice
//! speaking for less than [`LEAST_MS`] in all, a cough, a door or a word
//! from someone passing, is no one: its turns are left out, and what it said
//! goes to the voice heard nearest. With fewer than two voices left, the
//! microphone heard only the note taker.

use screenwide_transcriber::SpeakerTurn;

use super::bleed::without_bleed;

/// How long a voice speaks in all, in milliseconds, to count as someone in
/// the room.
const LEAST_MS: u64 = 10_000;

/// `microphone` with the call it heard, played as `system`, silenced; both
/// 16-bit samples from the notes' start.
pub fn without_call(microphone: &[i16], system: &[i16]) -> Vec<i16> {
  let mut pcm: Vec<f32> = microphone
    .iter()
    .map(|&sample| f32::from(sample) / 32_768.0)
    .collect();
  let _ = without_bleed(&mut pcm, system, 0);
  pcm
    .into_iter()
    .map(|sample| (sample * 32_768.0).clamp(-32_768.0, 32_767.0) as i16)
    .collect()
}

/// The turns of the voices in `turns` that speak long enough to be someone,
/// or none where fewer than two do.
pub fn voices(turns: Vec<SpeakerTurn>) -> Vec<SpeakerTurn> {
  let mut spoken: Vec<(u32, u64)> = Vec::new();
  for turn in &turns {
    let length = turn.end_ms.saturating_sub(turn.start_ms);
    match spoken.iter_mut().find(|(voice, _)| *voice == turn.speaker) {
      Some((_, total)) => *total += length,
      None => spoken.push((turn.speaker, length)),
    }
  }
  let people: Vec<u32> = spoken
    .into_iter()
    .filter(|(_, total)| *total >= LEAST_MS)
    .map(|(voice, _)| voice)
    .collect();
  if people.len() < 2 {
    return Vec::new();
  }
  turns
    .into_iter()
    .filter(|turn| people.contains(&turn.speaker))
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  fn turn(speaker: u32, start_s: u64, end_s: u64) -> SpeakerTurn {
    SpeakerTurn {
      start_ms: start_s * 1_000,
      end_ms: end_s * 1_000,
      speaker,
    }
  }

  #[test]
  fn one_voice_is_the_note_taker_alone() {
    assert!(voices(vec![turn(0, 0, 30), turn(0, 40, 90)]).is_empty());
  }

  #[test]
  fn two_people_who_both_speak_are_both_kept() {
    let turns = voices(vec![turn(0, 0, 12), turn(1, 12, 30), turn(0, 30, 40)]);
    assert_eq!(turns.len(), 3);
  }

  #[test]
  fn a_voice_heard_for_moments_is_no_one() {
    // A cough and a word from someone passing beside two people talking.
    let turns = voices(vec![
      turn(0, 0, 20),
      turn(2, 20, 21),
      turn(1, 21, 40),
      turn(2, 50, 52),
    ]);
    assert!(turns.iter().all(|turn| turn.speaker != 2));
    assert_eq!(turns.len(), 2);
  }

  #[test]
  fn the_note_taker_with_a_passing_voice_is_alone() {
    assert!(voices(vec![turn(0, 0, 60), turn(1, 60, 63)]).is_empty());
  }
}
