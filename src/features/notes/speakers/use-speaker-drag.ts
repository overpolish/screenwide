// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

import { useReducedMotion } from "motion/react";
import {
  type PointerEvent as ReactPointerEvent,
  useEffect,
  useRef,
  useState,
} from "react";

import { motionDurations } from "../../../lib/motion";

// A speaker's pill dragged onto another's merges the first into the second.
// A press anywhere on the pill can carry it, its avatar and share included;
// one that never travels is left to the pill's own controls, so a click
// still plays a voice, edits a name or chooses a share. Once it travels, a
// button pressed is let go without pressing, a name the press focused lets
// go of the caret, and the click that ends the drag goes nowhere. A press
// inside a name already being edited selects its text instead, as a field
// does. The pill follows the pointer within its strip, passing it through to
// the pill under it, which is told as the one it would merge into. Let go
// anywhere else, or given up with Escape, it travels back to its place.

/** How far, in px, a press travels before it drags, as the editor's drags. */
const DRAG_PX = 4;

/** Finds a pill by the speaker it names (`data-speaker`). */
const SPEAKER_PILL = "[data-speaker]";
/** How far, in px, past its outline a pill still takes a drop, so its edge
 * and the gap beside it count as well as what it holds. */
const DROP_SLACK_PX = 4;
/** Laid on the page while a pill is carried: the grabbing hand over
 * everything, whatever cursor what lies under the pointer asks for. */
const GRABBING = ["cursor-grabbing", "[&_*]:cursor-grabbing!"];

type Drag = {
  /** The speaker being dragged. */
  from: string;
  /** Let go away from any pill, and on its way back to its place. */
  isReturning: boolean;
  /** How far the pill has been carried from where it was pressed, in px. */
  offset: { x: number; y: number };
  /** The speaker under the pointer, other than the one dragged. */
  over: string | null;
};

export function useSpeakerDrag({
  isDisabled,
  onMerge,
}: {
  isDisabled: boolean;
  /** `from`'s pill was let go on `to`'s. */
  onMerge: (from: string, to: string) => void;
}) {
  const [drag, setDrag] = useState<Drag | null>(null);
  const reducesMotion = useReducedMotion() ?? false;
  const onMergeRef = useRef(onMerge);
  onMergeRef.current = onMerge;
  const stopRef = useRef<(() => void) | null>(null);
  const returningRef = useRef<ReturnType<typeof setTimeout> | undefined>(
    undefined,
  );
  useEffect(
    () => () => {
      stopRef.current?.();
      clearTimeout(returningRef.current);
    },
    [],
  );

  const press = (event: ReactPointerEvent<HTMLElement>, from: string) => {
    if (isDisabled || event.button !== 0) return;
    const editing = document.activeElement;
    if (
      editing instanceof HTMLElement &&
      editing.isContentEditable &&
      editing.contains(event.target as Node)
    )
      return;
    clearTimeout(returningRef.current);
    const start = { x: event.clientX, y: event.clientY };
    const { pointerId } = event;
    // The pill is carried no further than the strip it stands in.
    const list = event.currentTarget.parentElement;
    const pill = event.currentTarget.getBoundingClientRect();
    const strip = list?.getBoundingClientRect();
    // A press on the avatar or the share went to that button as well.
    const button = (event.target as Element).closest("button");
    let isCancellingButton = false;
    let isDragging = false;
    let over: string | null = null;
    const speakerAt = (x: number, y: number) => {
      const pill = [...document.querySelectorAll(SPEAKER_PILL)].find(
        (element) => {
          const box = element.getBoundingClientRect();
          return (
            element.getAttribute("data-speaker") !== from &&
            x >= box.left - DROP_SLACK_PX &&
            x <= box.right + DROP_SLACK_PX &&
            y >= box.top - DROP_SLACK_PX &&
            y <= box.bottom + DROP_SLACK_PX
          );
        },
      );
      return pill?.getAttribute("data-speaker") ?? null;
    };
    const onMove = (moved: PointerEvent) => {
      const travel = { x: moved.clientX - start.x, y: moved.clientY - start.y };
      if (!isDragging && Math.hypot(travel.x, travel.y) < DRAG_PX) return;
      if (!isDragging) {
        isDragging = true;
        // Taken by the strip, which ends an edit of the name the press began
        // and lets go of a button pressed, while keeping the keyboard in the
        // notes, where Undo is heard.
        list?.focus({ preventScroll: true });
        // Under both names: WebKit has long read only the prefixed one.
        const page = document.documentElement.style;
        page.setProperty("-webkit-user-select", "none");
        page.setProperty("user-select", "none");
        document.documentElement.classList.add(...GRABBING);
        // The button is let go without being pressed, so a drag never plays
        // a voice or chooses a share.
        if (button) {
          isCancellingButton = true;
          button.dispatchEvent(
            new PointerEvent("pointercancel", {
              bubbles: true,
              isPrimary: true,
              pointerId,
              pointerType: moved.pointerType,
            }),
          );
          isCancellingButton = false;
        }
      }
      // The press began a text selection, which the pointer would go on
      // drawing out across the page.
      window.getSelection()?.removeAllRanges();
      over = speakerAt(moved.clientX, moved.clientY);
      const offset = strip
        ? {
            x: Math.min(
              Math.max(travel.x, strip.left - pill.left),
              strip.right - pill.right,
            ),
            y: Math.min(
              Math.max(travel.y, strip.top - pill.top),
              strip.bottom - pill.bottom,
            ),
          }
        : travel;
      setDrag({ from, isReturning: false, offset, over });
    };
    const onKey = (key: KeyboardEvent) => {
      if (key.key !== "Escape") return;
      key.preventDefault();
      release(null);
    };
    // The click a drag ends with would press whatever it ends over.
    const swallowClick = (click: MouseEvent) => {
      click.preventDefault();
      click.stopPropagation();
    };
    const release = (to: string | null) => {
      if (isDragging) {
        window.addEventListener("click", swallowClick, true);
        setTimeout(() => {
          window.removeEventListener("click", swallowClick, true);
        });
      }
      stop();
      if (to) {
        onMergeRef.current(from, to);
        return;
      }
      if (!isDragging || reducesMotion) return;
      setDrag({
        from,
        isReturning: true,
        offset: { x: 0, y: 0 },
        over: null,
      });
      returningRef.current = setTimeout(() => {
        setDrag(null);
      }, motionDurations.travel * 1000);
    };
    const onUp = () => {
      release(isDragging ? over : null);
    };
    const onCancel = () => {
      if (!isCancellingButton) stop();
    };
    const stop = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("keydown", onKey, true);
      document.documentElement.style.removeProperty("-webkit-user-select");
      document.documentElement.style.removeProperty("user-select");
      document.documentElement.classList.remove(...GRABBING);
      stopRef.current = null;
      setDrag(null);
    };
    stopRef.current?.();
    stopRef.current = stop;
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("keydown", onKey, true);
  };

  return { drag, press };
}
