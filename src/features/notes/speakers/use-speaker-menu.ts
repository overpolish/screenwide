// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

import { t } from "../../../i18n/i18n";
import { boundsAnchor, usePopupMenu } from "../../popup-panel/use-popup-menu";

// A speaker's own menu, opened from their pill: merge them into another
// speaker, as dragging their pill onto that one does, or remove them and
// everything they said.

const MENU_PREFIX = "notes-speaker-menu:";
const MENU_WIDTH = 220;
/** Ahead of the speaker merged into, which follows it in the item's id. */
const MERGE = "merge:";
const REMOVE = "remove";

export function useSpeakerMenu({
  onMerge,
  onRemove,
  speakers,
}: {
  /** Gives every turn of `from`'s to `to`. */
  onMerge: (from: string, to: string) => void;
  /** Takes out everything `name` said. */
  onRemove: (name: string) => void;
  speakers: readonly string[];
}) {
  const openMenu = usePopupMenu({
    idPrefix: MENU_PREFIX,
    label: t("notes-view-speaker-menu"),
    mode: "menu",
    onSelect: (id, speaker) => {
      if (id === REMOVE) onRemove(speaker);
      else if (id.startsWith(MERGE)) onMerge(speaker, id.slice(MERGE.length));
    },
    width: MENU_WIDTH,
  });
  return (name: string, anchor: DOMRect) => {
    void openMenu({
      anchor: boundsAnchor(anchor),
      context: name,
      items: [
        ...speakers
          .filter((other) => other !== name)
          .map((other) => ({
            id: `${MERGE}${other}`,
            label: other,
            section: t("notes-view-speaker-merge-into"),
          })),
        { id: REMOVE, label: t("notes-view-speaker-remove") },
      ],
    });
  };
}
