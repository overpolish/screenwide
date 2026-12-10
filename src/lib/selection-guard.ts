// SPDX-FileCopyrightText: 2026 overpolish
// SPDX-License-Identifier: GPL-3.0-or-later

/**
 * Text is selected only where the stylesheet lets it be (`index.css`): the
 * field being edited, and text marked selectable on purpose. WebKit still
 * focuses a field that a drag begun elsewhere crosses, without saying a
 * selection starts, and selects in it from there. A field focused by a drag
 * that did not begin in it lets go of the focus and of what was selected; one
 * pressed into, or focused by a click on its label, keeps both.
 */
export function installSelectionGuard() {
  let pressed: Element | null = null;
  let isDragging = false;
  const press = (event: PointerEvent) => {
    pressed = event.target instanceof Element ? event.target : null;
    isDragging = false;
  };
  const move = (event: PointerEvent) => {
    if (pressed && event.buttons !== 0) isDragging = true;
  };
  const release = () => {
    pressed = null;
    isDragging = false;
  };
  const focus = (event: FocusEvent) => {
    const field = event.target;
    if (
      !isDragging ||
      !pressed ||
      !(
        field instanceof HTMLInputElement ||
        field instanceof HTMLTextAreaElement
      ) ||
      field.contains(pressed)
    )
      return;
    field.setSelectionRange(field.selectionStart, field.selectionStart);
    field.blur();
  };
  document.addEventListener("pointerdown", press, true);
  document.addEventListener("pointermove", move, true);
  document.addEventListener("pointerup", release, true);
  document.addEventListener("pointercancel", release, true);
  document.addEventListener("focusin", focus, true);
  return () => {
    document.removeEventListener("pointerdown", press, true);
    document.removeEventListener("pointermove", move, true);
    document.removeEventListener("pointerup", release, true);
    document.removeEventListener("pointercancel", release, true);
    document.removeEventListener("focusin", focus, true);
  };
}
