// A key pressed alone to reach another one says nothing of how the player is working.
const MODIFIERS = new Set(["Alt", "Control", "Meta", "Shift"]);
const MARK = "data-pointer";

/**
 * Marks the root element while the player works with the pointer, for the stylesheet to draw no focus ring: a menu or
 * dialog focused by script can carry the ring back to the button that was clicked. A press marks, a key takes the mark
 * away. A click with no press, as VoiceOver, Enter and Space make, marks nothing. Returns how to stop.
 */
export function markPointer(): () => void {
  const root = document.documentElement;
  const onPointer = () => root.setAttribute(MARK, "");
  const onKey = (event: KeyboardEvent) => {
    if (!MODIFIERS.has(event.key)) root.removeAttribute(MARK);
  };
  // Capture, so that a control that keeps the event to itself still counts, and the mark is there before focus moves.
  // A press that is stopped from becoming a mousedown, as on a menu's button, is still a pointerdown.
  document.addEventListener("pointerdown", onPointer, true);
  document.addEventListener("keydown", onKey, true);
  return () => {
    document.removeEventListener("pointerdown", onPointer, true);
    document.removeEventListener("keydown", onKey, true);
    root.removeAttribute(MARK);
  };
}
