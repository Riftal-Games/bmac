import { useLayoutEffect, useRef, useState, type RefObject } from "react";

const fade =
  "pointer-events-none absolute inset-x-0 h-4 border-border to-transparent transition-opacity duration-(--duration-fast) ease-(--ease-out)";

/**
 * For the one child of a box with cues, which holds all of its content. It clips what is drawn past its laid-out edges,
 * as a selection sliding in from below is. Such a drawing makes a box's scrollHeight larger while it moves, and no
 * event tells when that ends. Padding that keeps a focus ring whole at the content's edge goes here, not on the box.
 */
export const scrollContent = "relative flex shrink-0 flex-col overflow-clip";

/**
 * For a box that scrolls. `cues` is a line and a short fade over each edge with more behind it, as macOS mostly hides
 * scroll bars; the fade alone is invisible when the edge falls between two rows. The caller puts them beside the box,
 * in a positioned wrapper, and calls `onScroll` as the box scrolls. `top` and `bottom` place them on its edges and
 * `from` is the colour behind the box. The caller also calls `onFocus` as focus moves in the box. A list that grows or
 * shrinks, or a window that changes size, scrolls the box's focused element back into view if it was in view before,
 * and leaves a box the player has scrolled away from it. The box's content sits in one {@link scrollContent}: with it,
 * the cues depend on nothing but that child's size, the box's own and its scrolling. The box's scroll padding keeps the
 * element and its focus ring clear of the edges. `end` is how much empty space the content ends with, which hidden on
 * its own is not more to see.
 */
export function useScrollCues(
  boxRef: RefObject<HTMLElement | null>,
  { top, bottom, from, end = 0 }: { top: string; bottom: string; from: string; end?: number },
) {
  const [above, setAbove] = useState(false);
  const [below, setBelow] = useState(false);
  const sizes = useRef("");
  // The focused element, if the whole of it was in view when last looked at with the box at this size.
  const inView = useRef<Element | null>(null);
  const look = () => {
    const element = boxRef.current;
    const focused = document.activeElement;
    inView.current = null;
    if (!element || !focused || focused === element || !element.contains(focused)) return;
    const box = element.getBoundingClientRect();
    const own = focused.getBoundingClientRect();
    if (own.top >= box.top - 1 && own.bottom <= box.bottom + 1) inView.current = focused;
  };
  const onScroll = () => {
    const element = boxRef.current;
    if (!element) return;
    // A pixel of slack, as a scrolled position can be a fraction.
    setAbove(element.scrollTop > 1);
    setBelow(element.scrollTop + element.clientHeight < element.scrollHeight - 1 - end);
    // At a new size, where the element is now says nothing of where the player had it: the browser can have moved the
    // box itself, and can report that scroll before the change of size.
    const now = `${element.clientHeight} ${element.scrollHeight}`;
    if (now !== sizes.current) {
      sizes.current = now;
      if (inView.current !== null && inView.current === document.activeElement) {
        inView.current.scrollIntoView?.({ block: "nearest" });
      }
    }
    look();
  };
  // After every draw, as the box's content can be another, and when it or its content changes size.
  useLayoutEffect(() => {
    onScroll();
    const element = boxRef.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(onScroll);
    for (const each of [element, ...element.children]) observer.observe(each);
    return () => observer.disconnect();
  });
  const cues = (
    <>
      <span
        aria-hidden
        data-testid="more-above"
        className={`${fade} ${from} ${top} border-t bg-linear-to-b ${above ? "" : "opacity-0"}`}
      />
      <span
        aria-hidden
        data-testid="more-below"
        className={`${fade} ${from} ${bottom} border-b bg-linear-to-t ${below ? "" : "opacity-0"}`}
      />
    </>
  );
  return { onScroll, onFocus: look, cues };
}
