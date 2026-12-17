import { MotionConfig, motion } from "motion/react";
import { lazy, Suspense } from "react";
import { useAppVersion } from "./useAppVersion";
import { WindowFooter } from "./WindowFooter";

// `__BMAC_DEV__` is a build-time constant, so a release bundle drops the developer screens' code entirely.
const GetTheGame = __BMAC_DEV__
  ? lazy(() => import("./versions/GetTheGame").then((module) => ({ default: module.GetTheGame })))
  : null;

function OpeningScreen() {
  return (
    <div role="status" aria-label="Opening the developer screen" className="flex flex-1 items-center justify-center">
      <span className="size-6 animate-spin rounded-full border-2 border-accent border-t-transparent" />
    </div>
  );
}

function Welcome() {
  return (
    <div className="flex flex-1 items-center justify-center">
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
      </motion.section>
    </div>
  );
}

export default function App({ devMode = __BMAC_DEV__ }: { devMode?: boolean }) {
  const { state: version, retry } = useAppVersion();

  return (
    <MotionConfig reducedMotion="user">
      <div className="flex h-full flex-col">
        <main className="relative flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto">
          <div
            aria-hidden
            className="pointer-events-none absolute -top-40 left-1/2 h-96 w-[42rem] -translate-x-1/2 rounded-full bg-accent/15 blur-3xl"
          />
          {devMode && GetTheGame ? (
            <Suspense fallback={<OpeningScreen />}>
              <GetTheGame />
            </Suspense>
          ) : (
            <Welcome />
          )}
        </main>
        <WindowFooter version={version} onRetry={retry} />
      </div>
    </MotionConfig>
  );
}
