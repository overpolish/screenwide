// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

import { describe, expect, it } from "vitest";

import {
  assignRun,
  editTurn,
  isInRoom,
  parseNotes,
  removeSpeaker,
  removeTurns,
  renameSpeaker,
  runsOf,
  speakerName,
  speakerShares,
  speakersOf,
  writeNotes,
} from "./notes-document";

// As the app writes them.
const NOTES = [
  "# Notes 2026-05-04 at 10.30.00",
  "",
  "**Me:** Can Speaker 1 take the docs?",
  "",
  "**Speaker 1:** Yes, by Friday.",
  "",
  "**Speaker 1:** I'll send it over.",
  "",
  "**Speaker 2:** Thanks.",
  "",
].join("\n");

describe("notes", () => {
  it("are written back exactly as the app wrote them", () => {
    expect(writeNotes(parseNotes(NOTES))).toBe(NOTES);
  });

  it("keep a paragraph typed by hand as no one's", () => {
    const notes = parseNotes(`${NOTES}\nAction items for next week.\n`);
    expect(notes.turns[notes.turns.length - 1]).toEqual({
      speaker: null,
      text: "Action items for next week.",
    });
    expect(writeNotes(notes)).toContain("\n\nAction items for next week.\n");
  });

  it("keep a turn one paragraph when a blank line is typed into it", () => {
    const notes = editTurn(parseNotes(NOTES), 1, "Yes.\n\n\nBy Friday.");
    expect(parseNotes(writeNotes(notes)).turns[1]).toEqual({
      speaker: "Speaker 1",
      text: "Yes.\nBy Friday.",
    });
  });

  it("show one speaker's turns in a row under their name once", () => {
    expect(runsOf(parseNotes(NOTES))).toEqual([
      { end: 1, speaker: "Me", start: 0 },
      { end: 3, speaker: "Speaker 1", start: 1 },
      { end: 4, speaker: "Speaker 2", start: 3 },
    ]);
  });

  it("rename a speaker in every turn of theirs and nowhere else", () => {
    const renamed = renameSpeaker(parseNotes(NOTES), "Speaker 1", "Priya");
    expect(speakersOf(renamed)).toEqual(["Me", "Priya", "Speaker 2"]);
    expect(writeNotes(renamed)).toContain(
      "**Me:** Can Speaker 1 take the docs?",
    );
  });

  it("give one run to another speaker and leave the rest", () => {
    const notes = parseNotes(NOTES);
    const [, speakerOne] = runsOf(notes);
    const given = assignRun(notes, speakerOne, "Speaker 2");
    expect(given.turns.map(({ speaker }) => speaker)).toEqual([
      "Me",
      "Speaker 2",
      "Speaker 2",
      "Speaker 2",
    ]);
  });

  it("take a name that cannot end a speaker's label early", () => {
    expect(speakerName("  **Dr: Lee** ")).toBe("Dr Lee");
  });

  it("share the words said among the speakers", () => {
    expect(speakerShares(parseNotes(NOTES))).toEqual([
      { name: "Me", share: 6 / 14 },
      { name: "Speaker 1", share: 7 / 14 },
      { name: "Speaker 2", share: 1 / 14 },
    ]);
  });

  it("leave a cleared turn out of the file, speaker and all", () => {
    const cleared = editTurn(parseNotes(NOTES), 3, "  ");
    const written = writeNotes(cleared);
    expect(written).not.toContain("Speaker 2");
    expect(speakersOf(parseNotes(written))).toEqual(["Me", "Speaker 1"]);
  });

  it("remove a run of turns and leave a speaker with none out", () => {
    const notes = parseNotes(NOTES);
    const [, speakerOne] = runsOf(notes);
    const removed = removeTurns(notes, speakerOne.start, speakerOne.end);
    expect(speakersOf(removed)).toEqual(["Me", "Speaker 2"]);
    expect(writeNotes(removed)).not.toContain("Friday");
  });

  it("remove a speaker and all they said, joining the runs around them", () => {
    const notes = parseNotes(
      [
        "**Speaker 1:** First point.",
        "",
        "**Speaker 2:** Sorry, you cut out.",
        "",
        "**Speaker 1:** Second point.",
        "",
        "**Speaker 2:** Got it.",
        "",
      ].join("\n"),
    );
    const removed = removeSpeaker(notes, "Speaker 2");
    expect(speakersOf(removed)).toEqual(["Speaker 1"]);
    expect(runsOf(removed)).toEqual([
      { end: 2, speaker: "Speaker 1", start: 0 },
    ]);
  });

  it("merge one speaker into another, joining runs that now meet", () => {
    const merged = renameSpeaker(parseNotes(NOTES), "Speaker 2", "Speaker 1");
    expect(speakersOf(merged)).toEqual(["Me", "Speaker 1"]);
    expect(runsOf(merged)).toEqual([
      { end: 1, speaker: "Me", start: 0 },
      { end: 4, speaker: "Speaker 1", start: 1 },
    ]);
  });

  it("keep someone heard in the room so as they are named", () => {
    const notes = { ...parseNotes(NOTES), inRoom: ["Speaker 2"] };
    const named = renameSpeaker(notes, "Speaker 2", "Tom");
    expect(isInRoom(named, "Tom")).toBe(true);
    expect(isInRoom(named, "Speaker 2")).toBe(false);
  });

  it("give a merge the look of the speaker merged into", () => {
    const notes = { ...parseNotes(NOTES), inRoom: ["Speaker 2"] };
    expect(renameSpeaker(notes, "Speaker 2", "Speaker 1").inRoom).toEqual([]);
    expect(renameSpeaker(notes, "Speaker 1", "Speaker 2").inRoom).toEqual([
      "Speaker 2",
    ]);
  });

  it("forget someone heard in the room once nothing of theirs is left", () => {
    const notes = { ...parseNotes(NOTES), inRoom: ["Speaker 2"] };
    expect(removeSpeaker(notes, "Speaker 2").inRoom).toEqual([]);
    // A name given afterwards to someone on the call brings no look with it.
    const reused = renameSpeaker(
      removeSpeaker(notes, "Speaker 2"),
      "Speaker 1",
      "Speaker 2",
    );
    expect(isInRoom(reused, "Speaker 2")).toBe(false);
  });
});
