import { MotionConfig, motion } from "motion/react";
import { useAppVersion, type VersionState } from "./useAppVersion";

function VersionBadge({ state }: { state: VersionState }) {
  if (state.status === "loading") {
    return (
      <span
        role="status"
        aria-label="Loading version"
        className="inline-block h-6 w-20 animate-pulse rounded-full bg-surface"
      />
    );
  }
  if (state.status === "error") {
    return (
      <span
        role="alert"
        className="rounded-full border border-danger/40 bg-danger/10 px-3 py-1 font-mono text-xs text-danger"
      >
        Backend unavailable
      </span>
    );
  }
  return (
    <span
      data-testid="app-version"
      className="rounded-full border border-border bg-surface px-3 py-1 font-mono text-xs text-text-muted"
    >
      v{state.version}
    </span>
  );
}

export default function App() {
  const version = useAppVersion();

  return (
    <MotionConfig reducedMotion="user">
      <main className="relative flex h-full items-center justify-center overflow-hidden">
        <div
          aria-hidden
          className="pointer-events-none absolute -top-40 left-1/2 h-96 w-[42rem] -translate-x-1/2 rounded-full bg-accent/15 blur-3xl"
        />
        <motion.section
          initial={{ opacity: 0, y: 12, scale: 0.98 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          transition={{ duration: 0.42, ease: [0.22, 1, 0.36, 1] }}
          className="relative flex w-[22rem] flex-col items-center gap-5 rounded-lg border border-border bg-bg-raised px-10 py-12 text-center shadow-[var(--shadow-raised)]"
        >
          <motion.div
            whileHover={{ rotate: -6, scale: 1.05 }}
            whileTap={{ scale: 0.95 }}
            className="grid size-16 place-items-center rounded-md bg-accent text-accent-ink shadow-[var(--glow-accent)]"
          >
            <span className="font-display text-3xl font-bold">b</span>
          </motion.div>
          <div className="flex flex-col gap-1">
            <h1 className="font-display text-3xl font-semibold tracking-tight">bmac</h1>
            <p className="text-sm text-text-muted">Minecraft Bedrock, native on your Mac.</p>
          </div>
          <VersionBadge state={version} />
        </motion.section>
      </main>
    </MotionConfig>
  );
}
