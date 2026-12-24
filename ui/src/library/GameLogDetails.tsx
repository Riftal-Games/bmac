import { AnimatePresence, motion } from "motion/react";
import { memo, useId, useLayoutEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import type { GameLog } from "../game/gameLog";
import { ChevronIcon } from "./icons";
import { LogLines } from "./LogLines";
import { ease, focusRing } from "./motion";
import { DETAILS, GAME_LOG, LOG_EMPTY } from "./profileText";

// A batch is drawn once: a new one leaves the lines before it alone.
const Chunk = memo(LogLines);

// How near the bottom, in pixels, still counts as at the bottom, so a scroll that stops a hair short resumes following.
const FOLLOW_SLACK = 8;

function LogRegion({ id, log }: { id: string; log: GameLog }) {
  const { chunks, count } = useSyncExternalStore(log.subscribe, log.snapshot);
  const region = useRef<HTMLDivElement>(null);
  // A ref, not state: whether to follow changes on every scroll and is read only after lines arrive.
  const following = useRef(true);
  // The newest chunk and its top as last drawn. Lines arrive below it, so whatever it moved up by is the height of
  // the lines dropped from the top.
  const anchor = useRef<{ id: number; top: number } | null>(null);

  useLayoutEffect(() => {
    const element = region.current;
    if (!element) return;
    const chunkAt = (id: number) => element.querySelector<HTMLElement>(`[data-chunk="${id}"]`);
    if (following.current) element.scrollTop = element.scrollHeight;
    else if (anchor.current) {
      const kept = chunkAt(anchor.current.id);
      // Gone means everything the player was reading has been dropped.
      element.scrollTop = kept ? element.scrollTop - (anchor.current.top - kept.offsetTop) : 0;
    }
    const newest = chunks.at(-1);
    const drawn = newest ? chunkAt(newest.id) : null;
    anchor.current = newest && drawn ? { id: newest.id, top: drawn.offsetTop } : null;
  }, [chunks]);

  return (
    <div
      ref={region}
      id={id}
      role="log"
      aria-label={GAME_LOG}
      // Read on demand: announcing every line would drown everything else out.
      aria-live="off"
      tabIndex={0}
      onScroll={(event) => {
        const element = event.currentTarget;
        following.current = element.scrollTop + element.clientHeight >= element.scrollHeight - FOLLOW_SLACK;
      }}
      className={`relative h-72 cursor-text overflow-y-auto overscroll-contain rounded-md border border-border bg-bg-raised px-4 py-3 font-mono text-xs leading-5 text-text-muted shadow-[var(--shadow-raised)] select-text selection:bg-tile selection:text-text ${focusRing}`}
    >
      {count === 0 ? (
        <p className="flex h-full items-center justify-center font-sans text-sm text-text-muted select-none">
          {LOG_EMPTY}
        </p>
      ) : (
        chunks.map((chunk) => <Chunk key={chunk.id} id={chunk.id} lines={chunk.lines} />)
      )}
    </div>
  );
}

/**
 * The game's log behind a closed Details, under the profile header. `lead` sits before the button in its row, so a
 * line about the game, such as a crash, carries Details as its step. The lines live in `log`, not here, so closing
 * Details keeps them.
 */
export function GameLogDetails({ log, lead }: { log: GameLog; lead?: ReactNode }) {
  const [open, setOpen] = useState(false);
  const regionId = useId();
  return (
    <div className="flex flex-col gap-2">
      <div className="flex min-h-(--control-height) items-center justify-end gap-3">
        {lead}
        <motion.button
          type="button"
          aria-expanded={open}
          aria-controls={open ? regionId : undefined}
          onClick={() => setOpen((was) => !was)}
          whileTap={{ scale: 0.97 }}
          className={`group flex h-(--control-height) shrink-0 items-center gap-1.5 rounded-sm px-2.5 text-[13px] font-medium transition-colors duration-(--duration-fast) ease-(--ease-out) hover:bg-surface hover:text-text ${
            open ? "text-text" : "text-text-muted"
          } ${focusRing}`}
        >
          <span
            className={`flex transition-transform duration-(--duration-base) ease-(--ease-out) ${open ? "" : "-rotate-90"}`}
          >
            <ChevronIcon />
          </span>
          {DETAILS}
        </motion.button>
      </div>
      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            key="log"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.24, ease }}
            // Room for the focus ring, which the clip would otherwise cut.
            className="-m-1 overflow-hidden p-1"
          >
            <LogRegion id={regionId} log={log} />
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
