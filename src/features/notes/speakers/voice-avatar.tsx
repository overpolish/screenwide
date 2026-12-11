// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

import { Square, Volume2 } from "lucide-react";

import { t } from "../../../i18n/i18n";
import { IconToggleButton } from "../../../primitives/button/icon-button";
import { IconSwap } from "../../../primitives/icon-swap/icon-swap";

import { SpeakerAvatar } from "./speaker-avatar";

// A speaker's avatar in the speakers strip. While their voice can be heard,
// which lasts until they are named, the avatar is the button that plays it;
// named, the button gives way to their initials where it stood, so the pill
// keeps its size and nothing beside it moves. Someone heard in the room is
// drawn as the note taker is, in the primary ink, so the button cannot fill
// to say it is playing: its glyph says so instead.

export function VoiceAvatar({
  isInRoom,
  isPlaying,
  name,
  onHear,
}: {
  /** Heard by the microphone with the note taker. */
  isInRoom: boolean;
  isPlaying: boolean;
  name: string;
  /** Plays or stops their voice; absent when it cannot be heard. */
  onHear?: () => void;
}) {
  const label = t("notes-view-speaker-hear", { speaker: name });
  return (
    <span className="relative size-7 shrink-0">
      <IconSwap swapKey={onHear ? "voice" : "avatar"}>
        {!onHear ? (
          <SpeakerAvatar isInRoom={isInRoom} name={name} />
        ) : isInRoom ? (
          <IconToggleButton
            aria-label={label}
            className="size-7 rounded-full bg-primary text-on-primary data-[hovered]:bg-primary-hover data-[pressed]:bg-primary-pressed"
            isSelected={isPlaying}
            off={<Volume2 aria-hidden className="size-icon-sm" />}
            onChange={onHear}
          >
            <Square aria-hidden className="size-icon-sm fill-current" />
          </IconToggleButton>
        ) : (
          <IconToggleButton
            aria-label={label}
            className="size-7 rounded-full"
            isSelected={isPlaying}
            onChange={onHear}
          >
            <Volume2 aria-hidden className="size-icon-sm" />
          </IconToggleButton>
        )}
      </IconSwap>
    </span>
  );
}
