import { motion } from "motion/react";
import { useRef } from "react";
import { useAppVersion, type VersionState } from "../useAppVersion";
import { ease, focusRing } from "./motion";
import { SettingsVersions, type VersionsControl } from "./SettingsVersions";

const swap = {
  initial: { opacity: 0, y: 4 },
  animate: { opacity: 1, y: 0 },
  transition: { duration: 0.22, ease },
};

function VersionLine({ state, onRetry }: { state: VersionState; onRetry: () => void }) {
  if (state.status === "loading") {
    return (
      <motion.span key="loading" {...swap} role="status" aria-label="Loading version" className="flex items-center">
        <span className="inline-block h-4 w-24 animate-pulse rounded-full bg-surface" />
      </motion.span>
    );
  }
  if (state.status === "error") {
    return (
      <motion.span key="error" {...swap} role="alert" className="flex items-center gap-3">
        <span aria-hidden className="size-1.5 rounded-full bg-danger shadow-[var(--glow-danger)]" />
        <span className="text-danger" title={state.message}>
          Version unavailable
        </span>
        <motion.button
          type="button"
          onClick={onRetry}
          whileHover={{ y: -1 }}
          whileTap={{ scale: 0.96 }}
          className={`h-(--control-height) rounded-md border border-border px-4 font-medium text-text transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface ${focusRing}`}
        >
          Retry
        </motion.button>
      </motion.span>
    );
  }
  return (
    <motion.span key="ready" {...swap} data-testid="app-version" className="text-text-muted">
      bmac {state.version}
    </motion.span>
  );
}

/** Settings names the launcher's version and lists the game versions, which it imports and deletes. */
export function SettingsPane({ versions }: { versions: VersionsControl }) {
  const { state, retry } = useAppVersion();
  const heading = useRef<HTMLHeadingElement>(null);
  return (
    <section aria-labelledby="settings-title" className="flex flex-col gap-5 p-8">
      <div className="flex h-14 items-center">
        <h1
          ref={heading}
          id="settings-title"
          tabIndex={-1}
          className={`rounded-sm text-title font-bold tracking-tight ${focusRing}`}
        >
          Settings
        </h1>
      </div>
      <div className="flex min-h-(--control-height) items-center text-sm">
        <VersionLine state={state} onRetry={retry} />
      </div>
      <SettingsVersions {...versions} headingRef={heading} />
    </section>
  );
}
