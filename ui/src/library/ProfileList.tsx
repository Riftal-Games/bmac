import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { Profile } from "../ipc/profiles";
import { ease, focusRing } from "./motion";
import { notDownloaded, versionLine } from "./profileText";

/** What the sidebar knows about the profiles: still loading, failed, or the list with the installed versions. */
export type ProfilesView =
  | { status: "loading" }
  | { status: "error" }
  | { status: "ready"; profiles: Profile[]; installed: readonly string[] | null; downloading: string | null };

function ProfileButton({
  profile,
  installed,
  downloading,
  playing,
  selected,
  onSelect,
}: {
  profile: Profile;
  installed: readonly string[] | null;
  downloading: string | null;
  playing: boolean;
  selected: boolean;
  onSelect: () => void;
}) {
  const id = useId();
  const button = useRef<HTMLButtonElement>(null);
  // The list scrolls, so a profile selected from elsewhere, as a new copy is, can be out of sight.
  useEffect(() => {
    if (selected) button.current?.scrollIntoView?.({ block: "nearest" });
  }, [selected]);
  const missing = profile.version === null || notDownloaded(profile.version, installed);
  const tile = selected ? "bg-tile" : missing ? "bg-surface-strong" : "bg-tile-deep group-hover:bg-tile/70";
  return (
    <motion.button
      ref={button}
      type="button"
      aria-current={selected ? "page" : undefined}
      aria-labelledby={`${id}-name`}
      aria-describedby={`${id}-line`}
      onClick={onSelect}
      whileTap={{ scale: 0.98 }}
      className={`group relative flex h-13 shrink-0 items-center gap-3 rounded-sm px-2.5 text-left transition-colors duration-(--duration-fast) ease-(--ease-out) ${
        selected ? "" : "hover:bg-surface/50"
      } ${focusRing}`}
    >
      {selected && (
        <motion.span
          layoutId="library-selection"
          aria-hidden
          transition={{ duration: 0.28, ease }}
          className="absolute inset-0 rounded-sm bg-surface"
        />
      )}
      <span
        aria-hidden
        className={`relative size-7 shrink-0 rounded-[7px] transition-colors duration-(--duration-base) ease-(--ease-out) ${tile}`}
      >
        <AnimatePresence>
          {playing && (
            <motion.span
              data-testid="playing-dot"
              initial={{ scale: 0 }}
              animate={{ scale: 1 }}
              exit={{ scale: 0 }}
              transition={{ duration: 0.2, ease }}
              className="absolute -top-0.5 -right-0.5 flex size-2.5"
            >
              <span className="absolute inset-0 rounded-full bg-accent opacity-60 motion-safe:animate-ping" />
              <span className="relative size-2.5 rounded-full border-2 border-bg-raised bg-accent" />
            </motion.span>
          )}
        </AnimatePresence>
      </span>
      <span className="relative flex min-w-0 flex-1 flex-col">
        <span
          id={`${id}-name`}
          className={`truncate text-sm text-text ${selected ? "font-semibold" : "font-medium"}`}
        >
          {profile.name}
        </span>
        <span id={`${id}-line`} className="truncate text-xs text-text-muted">
          {versionLine(profile.version, installed, downloading, playing)}
        </span>
      </span>
    </motion.button>
  );
}

function Placeholders() {
  const reduced = useReducedMotion() ?? false;
  return (
    <div role="status" aria-label="Loading profiles" className="flex flex-col gap-1">
      {[0, 1, 2].map((row) => (
        <span
          key={row}
          aria-hidden
          className="flex h-13 items-center gap-3 px-2.5"
          style={{ opacity: 1 - row * 0.25 }}
        >
          <span
            className="size-7 shrink-0 animate-pulse rounded-[7px] bg-surface"
            style={{ animationDelay: reduced ? undefined : `${row * 120}ms` }}
          />
          <span className="flex flex-1 flex-col gap-1.5">
            <span
              className="h-3 w-24 animate-pulse rounded-full bg-surface"
              style={{ animationDelay: reduced ? undefined : `${row * 120}ms` }}
            />
            <span
              className="h-2.5 w-16 animate-pulse rounded-full bg-surface/70"
              style={{ animationDelay: reduced ? undefined : `${row * 120}ms` }}
            />
          </span>
        </span>
      ))}
    </div>
  );
}

function LoadFailed({ onRetry }: { onRetry: () => void }) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 4 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.22, ease }}
      role="alert"
      className="flex flex-col gap-2 px-1 py-1"
    >
      <span className="flex items-center gap-2 px-2 text-xs text-danger">
        <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-danger shadow-[var(--glow-danger)]" />
        Couldn't load profiles
      </span>
      <motion.button
        type="button"
        onClick={onRetry}
        whileTap={{ scale: 0.97 }}
        className={`flex h-(--control-height) w-full items-center justify-center rounded-md border border-border text-sm font-medium text-text transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface ${focusRing}`}
      >
        Retry
      </motion.button>
    </motion.div>
  );
}

const fade =
  "pointer-events-none absolute inset-x-0 h-4 border-border from-bg-raised to-transparent transition-opacity duration-(--duration-fast) ease-(--ease-out)";

/**
 * The profiles in a box that scrolls, so a long list never pushes Settings and the account out of the window. A line
 * and a short fade mark each edge with more behind it, as macOS mostly hides scroll bars. The fade alone is invisible
 * when the edge falls between two profiles.
 */
function Scroller({ children }: { children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const [above, setAbove] = useState(false);
  const [below, setBelow] = useState(false);
  const measure = () => {
    const element = box.current;
    if (!element) return;
    // A pixel of slack, as a scrolled position can be a fraction.
    setAbove(element.scrollTop > 1);
    setBelow(element.scrollTop + element.clientHeight < element.scrollHeight - 1);
  };
  // After every draw, as the list can change length, and on resize, as the window can change its height.
  useLayoutEffect(() => {
    measure();
    if (!box.current || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(box.current);
    return () => observer.disconnect();
  });
  return (
    <div className="relative flex min-h-0 flex-col">
      {/* The padding holds the focus ring of the first and last profile. The larger scroll padding keeps any profile
          scrolled to, by focus or by selection, and its ring clear of the edge and the fade. */}
      <motion.div
        ref={box}
        layoutScroll
        data-testid="profile-scroll"
        onScroll={measure}
        className="-m-1 flex min-h-0 scroll-py-5 flex-col gap-1 overflow-y-auto p-1"
      >
        {children}
      </motion.div>
      <span aria-hidden data-testid="more-above" className={`${fade} -top-1 border-t bg-linear-to-b ${above ? "" : "opacity-0"}`} />
      <span
        aria-hidden
        data-testid="more-below"
        className={`${fade} -bottom-1 border-b bg-linear-to-t ${below ? "" : "opacity-0"}`}
      />
    </div>
  );
}

/**
 * The sidebar's Profiles group. The caller puts it inside the frame's LayoutGroup, so the selection highlight slides
 * between profiles and places.
 */
export function ProfileList({
  view,
  selectedId,
  playingId = null,
  onSelect,
  onRetry,
}: {
  view: ProfilesView;
  selectedId: string | null;
  /** The profile whose game runs, if one does. */
  playingId?: string | null;
  onSelect: (id: string) => void;
  onRetry: () => void;
}) {
  const labelId = useId();
  const group = useRef<HTMLDivElement>(null);
  // Set by Retry, which the placeholders replace while the list loads again.
  const retried = useRef(false);
  useEffect(() => {
    if (!retried.current || view.status === "loading") return;
    retried.current = false;
    // Focus the player has put elsewhere stays there.
    if (document.activeElement !== null && document.activeElement !== document.body) return;
    const target =
      view.status === "error" ? '[role="alert"] button' : selectedId === null ? "button" : '[aria-current="page"]';
    group.current?.querySelector<HTMLElement>(target)?.focus();
  }, [view.status, selectedId]);
  return (
    <div ref={group} role="group" aria-labelledby={labelId} className="flex min-h-0 flex-col gap-1">
      <span
        id={labelId}
        className="px-3 pt-2.5 pb-1.5 text-xs font-semibold tracking-[0.04em] text-text-muted uppercase"
      >
        Profiles
      </span>
      {view.status === "loading" && <Placeholders />}
      {view.status === "error" && (
        <LoadFailed
          onRetry={() => {
            retried.current = true;
            onRetry();
          }}
        />
      )}
      {view.status === "ready" && (
        <Scroller>
          {view.profiles.map((profile, index) => (
            <motion.div
              key={profile.id}
              initial={{ opacity: 0, x: -6 }}
              animate={{ opacity: 1, x: 0 }}
              transition={{ duration: 0.24, ease, delay: Math.min(index, 6) * 0.03 }}
              className="flex shrink-0 flex-col"
            >
              <ProfileButton
                profile={profile}
                installed={view.installed}
                downloading={view.downloading}
                playing={profile.id === playingId}
                selected={profile.id === selectedId}
                onSelect={() => onSelect(profile.id)}
              />
            </motion.div>
          ))}
        </Scroller>
      )}
    </div>
  );
}
