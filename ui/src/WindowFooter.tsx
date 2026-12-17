import { motion } from "motion/react";
import type { VersionState } from "./useAppVersion";

const enter = {
  initial: { opacity: 0, y: 4 },
  animate: { opacity: 1, y: 0 },
  transition: { duration: 0.22, ease: [0.22, 1, 0.36, 1] as const },
};

function VersionSlot({ state, onRetry }: { state: VersionState; onRetry: () => void }) {
  if (state.status === "loading") {
    return (
      <motion.span
        key="loading"
        {...enter}
        role="status"
        aria-label="Loading version"
        className="flex items-center gap-2 text-text-faint"
      >
        <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-text-faint" />
        <span className="inline-block h-4 w-14 animate-pulse rounded-full bg-surface" />
      </motion.span>
    );
  }
  if (state.status === "error") {
    return (
      <motion.span key="error" {...enter} role="alert" className="flex items-center gap-2">
        <span className="h-1.5 w-1.5 rounded-full bg-danger shadow-[0_0_8px_var(--color-danger)]" />
        <span className="text-danger" title={state.message}>
          Backend unavailable
        </span>
        <motion.button
          type="button"
          onClick={onRetry}
          whileTap={{ scale: 0.94 }}
          className="rounded-full border border-danger/40 bg-danger/10 px-2.5 py-0.5 font-medium text-danger transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-danger/70 hover:bg-danger/20 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-danger"
        >
          Retry
        </motion.button>
      </motion.span>
    );
  }
  return (
    <motion.span key="ready" {...enter} className="flex items-center gap-2">
      <span className="h-1.5 w-1.5 rounded-full bg-accent shadow-[0_0_8px_var(--color-accent)]" />
      <span
        data-testid="app-version"
        className="rounded-full border border-border bg-surface px-2.5 py-0.5 font-mono text-text-muted transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-accent/50 hover:text-text"
      >
        v{state.version}
      </span>
    </motion.span>
  );
}

export function WindowFooter({ version, onRetry }: { version: VersionState; onRetry: () => void }) {
  return (
    <footer className="relative z-10 flex h-9 shrink-0 items-center justify-between border-t border-border bg-bg-raised/80 px-4 text-xs backdrop-blur-md">
      <span className="font-display font-semibold tracking-tight text-text-faint">bmac</span>
      <VersionSlot state={version} onRetry={onRetry} />
    </footer>
  );
}
