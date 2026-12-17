import { motion } from "motion/react";
import { Switch } from "radix-ui";
import { useId } from "react";
import { GoogleAccount } from "../google/GoogleAccount";
import { hasAccount, useGoogleAccount } from "../google/useGoogleAccount";
import { useGoogleTerms } from "../google/useGoogleTerms";
import type { RemoteVersion } from "../ipc/versions";
import { useRemoteVersions, type RemoteVersionsState } from "./useRemoteVersions";

const ease = [0.22, 1, 0.36, 1] as const;

const enter = {
  initial: { opacity: 0, y: 6 },
  animate: { opacity: 1, y: 0 },
  transition: { duration: 0.24, ease },
};

const focusRing = "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent";

function Badge({ tone, children }: { tone: "accent" | "warning" | "danger"; children: string }) {
  const tones = {
    accent: "border-accent/40 bg-accent/10 text-accent",
    warning: "border-warning/40 bg-warning/10 text-warning",
    danger: "border-danger/40 bg-danger/10 text-danger",
  };
  return (
    <span className={`rounded-full border px-2 py-0.5 text-[11px] font-medium whitespace-nowrap ${tones[tone]}`}>
      {children}
    </span>
  );
}

function VersionRow({ version, index, newest }: { version: RemoteVersion; index: number; newest: boolean }) {
  const series = version.name.split(".").slice(0, 2).join(".");
  return (
    <motion.li
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.24, ease, delay: Math.min(index, 12) * 0.025 }}
      className="group flex items-center gap-4 px-5 py-3 transition-colors duration-(--duration-fast) ease-(--ease-out) hover:bg-surface/60"
    >
      <span
        aria-hidden
        className={`grid h-10 w-12 shrink-0 place-items-center rounded-md border font-mono text-xs font-semibold transition-colors duration-(--duration-fast) ease-(--ease-out) ${
          version.runsOnThisMac
            ? "border-accent/30 bg-accent/10 text-accent group-hover:border-accent/60"
            : "border-border bg-surface text-text-faint"
        }`}
      >
        {series}
      </span>
      <div className="flex min-w-0 flex-1 flex-col">
        <span
          data-testid="version-name"
          className={`truncate font-mono text-sm font-semibold ${version.runsOnThisMac ? "text-text" : "text-text-muted"}`}
        >
          {version.name}
        </span>
        <span className="font-mono text-[11px] text-text-faint">build {version.code}</span>
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        {newest && <Badge tone="accent">Newest</Badge>}
        {version.beta && <Badge tone="warning">Beta</Badge>}
        {!version.runsOnThisMac && <Badge tone="danger">Won't run on this Mac</Badge>}
      </div>
    </motion.li>
  );
}

function LoadingState() {
  return (
    <motion.div key="loading" {...enter} role="status" aria-label="Loading game versions">
      <ul aria-hidden className="divide-y divide-border">
        {[0, 1, 2, 3, 4].map((row) => (
          <li key={row} className="flex items-center gap-4 px-5 py-3">
            <span
              className="h-10 w-12 animate-pulse rounded-md bg-surface"
              style={{ animationDelay: `${row * 90}ms` }}
            />
            <span className="flex flex-1 flex-col gap-2">
              <span
                className="h-3.5 w-28 animate-pulse rounded-full bg-surface"
                style={{ animationDelay: `${row * 90}ms` }}
              />
              <span
                className="h-2.5 w-20 animate-pulse rounded-full bg-surface/70"
                style={{ animationDelay: `${row * 90}ms` }}
              />
            </span>
          </li>
        ))}
      </ul>
      <p className="border-t border-border px-5 py-3 text-xs text-text-faint">Fetching the version list…</p>
    </motion.div>
  );
}

function EmptyState({ all, onShowAll, onRetry }: { all: boolean; onShowAll: () => void; onRetry: () => void }) {
  return (
    <motion.div key="empty" {...enter} className="flex flex-col items-center gap-4 px-8 py-14 text-center">
      <span
        aria-hidden
        className="grid size-14 place-items-center rounded-lg border border-dashed border-border bg-surface/40"
      >
        <span className="grid grid-cols-2 gap-1">
          <span className="size-2.5 rounded-sm bg-text-faint/40" />
          <span className="size-2.5 rounded-sm bg-text-faint/25" />
          <span className="size-2.5 rounded-sm bg-text-faint/25" />
          <span className="size-2.5 rounded-sm bg-accent/50" />
        </span>
      </span>
      <div className="flex max-w-sm flex-col gap-1">
        <h2 className="font-display text-lg font-semibold tracking-tight">
          {all ? "The version list is empty" : "No versions run on this Mac yet"}
        </h2>
        <p className="text-sm text-text-muted">
          {all
            ? "The version list came back with nothing in it. Try again in a moment."
            : "None of the listed releases run on this Mac. Every version, betas included, is in the full list."}
        </p>
      </div>
      <motion.button
        type="button"
        onClick={all ? onRetry : onShowAll}
        whileHover={{ y: -1 }}
        whileTap={{ scale: 0.96 }}
        className={`rounded-full bg-accent px-4 py-1.5 text-sm font-semibold text-accent-ink shadow-[var(--glow-accent)] transition-colors duration-(--duration-fast) ease-(--ease-out) hover:bg-accent-strong ${focusRing}`}
      >
        {all ? "Refresh" : "Show all versions"}
      </motion.button>
    </motion.div>
  );
}

function ErrorState({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <motion.div key="error" {...enter} role="alert" className="flex flex-col items-center gap-4 px-8 py-14 text-center">
      <span
        aria-hidden
        className="grid size-14 place-items-center rounded-full border border-danger/40 bg-danger/10 font-display text-2xl font-bold text-danger shadow-[0_0_24px_-8px_var(--color-danger)]"
      >
        !
      </span>
      <div className="flex max-w-sm flex-col gap-1">
        <h2 className="font-display text-lg font-semibold tracking-tight">Couldn't load the version list</h2>
        <p className="text-sm text-text-muted">
          bmac couldn't reach the version list. Check your internet connection, then try again.
        </p>
      </div>
      <motion.button
        type="button"
        onClick={onRetry}
        whileHover={{ y: -1 }}
        whileTap={{ scale: 0.96 }}
        className="rounded-full border border-danger/40 bg-danger/10 px-4 py-1.5 text-sm font-semibold text-danger transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-danger/70 hover:bg-danger/20 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-danger"
      >
        Retry
      </motion.button>
      <details className="group w-full max-w-sm text-left">
        <summary
          className={`mx-auto w-fit cursor-pointer list-none rounded-full px-2 py-0.5 text-xs text-text-faint transition-colors duration-(--duration-fast) ease-(--ease-out) hover:text-text-muted ${focusRing}`}
        >
          <span className="group-open:hidden">Show details</span>
          <span className="hidden group-open:inline">Hide details</span>
        </summary>
        <code className="mt-2 block rounded-md border border-border bg-bg px-3 py-2 font-mono text-[11px] break-words whitespace-pre-wrap text-text-muted select-text">
          {message}
        </code>
      </details>
    </motion.div>
  );
}

function ListBody({
  state,
  all,
  onShowAll,
  onRetry,
}: {
  state: RemoteVersionsState;
  all: boolean;
  onShowAll: () => void;
  onRetry: () => void;
}) {
  if (state.status === "loading") return <LoadingState />;
  if (state.status === "error") return <ErrorState message={state.message} onRetry={onRetry} />;
  if (state.versions.length === 0) return <EmptyState all={all} onShowAll={onShowAll} onRetry={onRetry} />;
  const newestIndex = state.versions.findIndex((version) => !version.beta && version.runsOnThisMac);
  return (
    <ul key={all ? "all" : "mac"} aria-label="Game versions" className="divide-y divide-border">
      {state.versions.map((version, index) => (
        <VersionRow key={`${version.name}-${version.code}`} version={version} index={index} newest={index === newestIndex} />
      ))}
    </ul>
  );
}

/** Developer-only: shown when `isDevMode()` is on. */
export function GetTheGame() {
  const { state, all, setAll, retry } = useRemoteVersions();
  const account = useGoogleAccount();
  // `terms.ready` is what downloads wait for: false while Google's terms are required and unanswered.
  const terms = useGoogleTerms(hasAccount(account.state));
  const switchId = useId();
  const count = state.status === "ready" ? state.versions.length : null;

  return (
    <motion.section
      aria-labelledby={`${switchId}-title`}
      initial={{ opacity: 0, y: 12 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.42, ease }}
      className="relative mx-auto flex w-full max-w-2xl flex-col gap-6 px-8 py-10"
    >
      <header className="flex items-end justify-between gap-6">
        <div className="flex flex-col gap-2">
          <span className="w-fit rounded-full border border-warning/40 bg-warning/10 px-2.5 py-0.5 text-[11px] font-medium tracking-wide text-warning uppercase">
            Developer preview
          </span>
          <h1 id={`${switchId}-title`} className="font-display text-3xl font-semibold tracking-tight">
            Get the game
          </h1>
          <p className="min-h-10 max-w-md text-sm text-text-muted">
            {all
              ? "Every listed version, newest first. Betas and versions that won't run on this Mac are marked."
              : "Versions that run on this Mac, newest first."}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-3 pb-1">
          <label htmlFor={switchId} className="cursor-pointer text-sm text-text-muted">
            Show all versions
          </label>
          <Switch.Root
            id={switchId}
            checked={all}
            onCheckedChange={setAll}
            className={`relative h-5 w-9 shrink-0 cursor-pointer rounded-full border border-border bg-surface transition-colors duration-(--duration-base) ease-(--ease-out) hover:border-accent/50 data-[state=checked]:border-accent data-[state=checked]:bg-accent ${focusRing}`}
          >
            <Switch.Thumb className="block size-3.5 translate-x-0.5 rounded-full bg-text-muted shadow-sm transition-transform duration-(--duration-base) ease-(--ease-out) data-[state=checked]:translate-x-[18px] data-[state=checked]:bg-accent-ink" />
          </Switch.Root>
        </div>
      </header>

      <GoogleAccount account={account} terms={terms} />

      <div className="overflow-hidden rounded-lg border border-border bg-bg-raised shadow-[var(--shadow-raised)]">
        <div className="flex items-center justify-between border-b border-border bg-surface/40 px-5 py-2.5 text-xs">
          <span className="font-medium text-text-muted">{all ? "All versions" : "Releases for this Mac"}</span>
          <span className="font-mono text-text-faint" aria-live="polite">
            {count === null ? "—" : `${count} ${count === 1 ? "version" : "versions"}`}
          </span>
        </div>
        <ListBody state={state} all={all} onShowAll={() => setAll(true)} onRetry={retry} />
      </div>
    </motion.section>
  );
}
