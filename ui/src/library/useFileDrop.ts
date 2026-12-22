import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { onContentDrag } from "../ipc/content";

/**
 * Listens for files dragged over the window, with one listener for as long as its owner is mounted. `onDrop` is the
 * one from the last render, so it acts on what is selected at the moment of the drop. Returns whether files are over
 * the window.
 */
export function useFileDrop(onDrop: () => void): boolean {
  const [over, setOver] = useState(false);
  const drop = useRef(onDrop);
  useLayoutEffect(() => {
    drop.current = onDrop;
  });

  useEffect(() => {
    let gone = false;
    let unlisten: (() => void) | null = null;
    onContentDrag((drag) => {
      // The listener of an unmounted owner can still hear events until its registration answers.
      if (gone) return;
      setOver(drag === "enter");
      if (drag === "drop") drop.current();
    }).then(
      (stop) => {
        if (gone) stop();
        else unlisten = stop;
      },
      // Without a listener there is no outline and no drop; Import still works.
      () => {},
    );
    return () => {
      gone = true;
      unlisten?.();
      setOver(false);
    };
  }, []);

  // A drag holds the pointer, so the page hearing it again means the drag is over, even if no leave said so.
  useEffect(() => {
    if (!over) return;
    const end = () => setOver(false);
    window.addEventListener("pointermove", end);
    window.addEventListener("pointerdown", end);
    return () => {
      window.removeEventListener("pointermove", end);
      window.removeEventListener("pointerdown", end);
    };
  }, [over]);

  return over;
}
