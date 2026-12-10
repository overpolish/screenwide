// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

import { useEffect, useLayoutEffect, useRef } from "react";

import { useFoundHighlight } from "../../lib/found-text";
import { cn, elementFocusVisible, focusStyles } from "../../lib/styling";

/** Every name edited here becomes a file name, so the characters Windows
 * forbids are refused as typed, matching what `sanitize_file_stem` strips in
 * Rust. Shown otherwise, the name would not match the file it is saved as. */
const FORBIDDEN_CHARACTERS = /[<>:"/\\|?*]/g;

const withoutForbidden = (text: string) =>
  text.replace(FORBIDDEN_CHARACTERS, "");

// Enter or a click away keeps the name, Escape puts it back. Nothing moves
// when editing starts, an emptied name keeps the one it had, and text styles
// come from the parent. The name is editable only while it is edited, from a
// press on it or from the keyboard: WebKit puts the caret at the editable
// text nearest a press, so an editable name took one beside it, and kept
// one that ended its edit.
/** A name edited where it is shown. */
export function EditableTitle({
  className,
  found,
  label,
  onChange,
  selectsAllOnFocus = false,
  title,
}: {
  /** The field's accessible name, such as "Project name". */
  label: string;
  onChange: (title: string) => void;
  title: string;
  className?: string;
  /** Search text, marked in the name. */
  found?: string;
  /** Selects the whole name when editing starts, so typing replaces it:
   * for a name given as a placeholder rather than chosen. */
  selectsAllOnFocus?: boolean;
}) {
  const titleRef = useRef<HTMLSpanElement>(null);
  // A press places the caret and moves it with the pointer until let go, so
  // a name focused by a press is selected as the press ends.
  const pressingRef = useRef(false);
  const selectsOnReleaseRef = useRef(false);
  const selectAll = (element: HTMLElement) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    const selection = window.getSelection();
    selection?.removeAllRanges();
    selection?.addRange(range);
  };
  useEffect(() => {
    const blurEditable = () => {
      const active = document.activeElement;
      const titleElement = titleRef.current;
      if (titleElement && active === titleElement) titleElement.blur();
    };
    const blurOnOutsidePointer = (event: PointerEvent) => {
      const active = document.activeElement;
      const titleElement = titleRef.current;
      if (
        !titleElement ||
        active !== titleElement ||
        active.contains(event.target as Node)
      ) {
        return;
      }
      titleElement.blur();
    };
    document.addEventListener("pointerdown", blurOnOutsidePointer, true);
    window.addEventListener("blur", blurEditable);
    return () => {
      document.removeEventListener("pointerdown", blurOnOutsidePointer, true);
      window.removeEventListener("blur", blurEditable);
    };
  }, []);
  useEffect(() => {
    const titleElement = titleRef.current;
    if (!titleElement) return;
    // The native event carries the text a key, dead key or AltGr chord
    // actually inserts. A composition cannot be cancelled, and a drop carries
    // no text here; leaving the field strips those.
    const refuseForbidden = (event: InputEvent) => {
      if (event.data && withoutForbidden(event.data) !== event.data) {
        event.preventDefault();
      }
    };
    titleElement.addEventListener("beforeinput", refuseForbidden);
    return () => {
      titleElement.removeEventListener("beforeinput", refuseForbidden);
    };
  }, []);
  useLayoutEffect(() => {
    if (titleRef.current && document.activeElement !== titleRef.current) {
      titleRef.current.textContent = title;
    }
  }, [title]);
  // After the name is set, so its letters are there to mark.
  useFoundHighlight(titleRef, found);

  return (
    <span
      aria-label={label}
      aria-multiline={false}
      autoCorrect="off"
      className={cn(
        "pointer-events-auto block cursor-text whitespace-nowrap text-start outline-none caret-fg focus:selection:bg-fg/25",
        focusStyles,
        elementFocusVisible,
        className,
      )}
      // Editable only while edited (`onPointerDown`, `onFocus`, `onBlur`).
      // A name runs in whichever direction it is written, not the window's.
      dir="auto"
      // Nothing is committed until the edit ends, so `title` is the name as
      // it stood before this edit - or as it arrived during it, where the
      // field took focus before the document had a name. An emptied name
      // keeps it rather than leaving the document nameless.
      onBlur={(event) => {
        const next =
          withoutForbidden(event.currentTarget.textContent)
            .replace(/\s+/g, " ")
            .trim() || title;
        event.currentTarget.textContent = next;
        event.currentTarget.removeAttribute("contenteditable");
        if (next !== title) onChange(next);
      }}
      onFocus={(event) => {
        const element = event.currentTarget;
        // Reached from the keyboard; a press made it editable already.
        if (!element.isContentEditable)
          element.contentEditable = "plaintext-only";
        if (pressingRef.current) {
          if (selectsAllOnFocus) selectsOnReleaseRef.current = true;
          return;
        }
        if (selectsAllOnFocus) {
          selectAll(element);
          return;
        }
        const selection = window.getSelection();
        selection?.selectAllChildren(element);
        selection?.collapseToEnd();
      }}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing) return;
        if (event.key === "Enter" || event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          if (event.key === "Escape") event.currentTarget.textContent = title;
          event.currentTarget.blur();
        }
      }}
      onPaste={(event) => {
        event.preventDefault();
        const selection = window.getSelection();
        if (!selection?.rangeCount) return;
        const range = selection.getRangeAt(0);
        if (!event.currentTarget.contains(range.commonAncestorContainer))
          return;
        const text = document.createTextNode(
          withoutForbidden(event.clipboardData.getData("text/plain")).replace(
            /\s+/g,
            " ",
          ),
        );
        range.deleteContents();
        range.insertNode(text);
        range.setStartAfter(text);
        range.collapse(true);
        selection.removeAllRanges();
        selection.addRange(range);
      }}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        // Before the press lands, so it places the caret where it is made.
        const element = event.currentTarget;
        element.contentEditable = "plaintext-only";
        pressingRef.current = true;
        window.addEventListener(
          "pointerup",
          () => {
            pressingRef.current = false;
            if (!selectsOnReleaseRef.current) return;
            selectsOnReleaseRef.current = false;
            if (document.activeElement === element) selectAll(element);
          },
          { capture: true, once: true },
        );
      }}
      ref={titleRef}
      role="textbox"
      spellCheck={false}
      tabIndex={0}
    />
  );
}
