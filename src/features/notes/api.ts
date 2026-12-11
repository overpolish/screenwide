// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

import { invoke } from "@tauri-apps/api/core";

import type { Notes } from "../../bindings/Notes";
import type { NotesIslandAction } from "../../bindings/NotesIslandAction";
import type { NotesIslandState } from "../../bindings/NotesIslandState";
import type { SensitiveFind } from "../../bindings/SensitiveFind";
import type { StartNotesOptions } from "../../bindings/StartNotesOptions";

export const startNotes = (options: StartNotesOptions) =>
  invoke<null>("start_notes", { options });

export const getNotesIslandState = () =>
  invoke<NotesIslandState | null>("notes_island_state");

export const runNotesIslandAction = (action: NotesIslandAction) =>
  invoke<null>("notes_island_action", { action });

/** The notes project the projects window was asked to show before it could
 * hear, by its manifest. */
export const takePendingNotes = () =>
  invoke<string | null>("take_pending_notes");

export const readNotes = (project: string) =>
  invoke<Notes>("read_notes", { project });

/** Saves the notes, with the words marked as not private in them, lower
 * case, and the speakers heard in the room, answering the numbers of the
 * speakers whose voice can still be heard: a speaker named since is heard
 * no more. */
export const saveNotes = (
  project: string,
  notes: {
    inRoom: readonly string[];
    markdown: string;
    notPrivate: readonly string[];
  },
) => invoke<number[]>("save_notes", { ...notes, project });

/** A few seconds of speaker `number`'s voice, as a WAV file. */
export const readVoiceClip = (project: string, number: number) =>
  invoke<ArrayBuffer>("read_voice_clip", { number, project });

export const copyNotesPath = (project: string) =>
  invoke<null>("copy_notes_path", { project });

/** What may be private in each of `texts`, the notes' paragraphs, in the
 * same order. */
export const findSensitive = (texts: string[]) =>
  invoke<SensitiveFind[][]>("find_sensitive", { texts });

/** Sent to the projects window with a notes project's manifest to show. */
export const OPEN_NOTES_EVENT = "notes://open";

/** Sent to the projects window as notes renamed while they were taken take
 * their new name, with the manifest they had and the one they have now. */
export const NOTES_MOVED_EVENT = "notes://moved";
