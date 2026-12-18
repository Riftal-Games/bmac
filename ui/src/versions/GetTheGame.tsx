import { motion, useReducedMotion } from "motion/react";
import { Switch } from "radix-ui";
import { useEffect, useId, useRef, type Ref } from "react";
import { playFailures } from "../google/playText";
import { quiet } from "../google/styles";
import type { GoogleAccountState } from "../google/useGoogleAccount";
import type { useGoogleTerms } from "../google/useGoogleTerms";
import type { RemoteVersion } from "../ipc/versions";
import { DownloadButton, DownloadPanel } from "./Download";
import { downloadAnnouncement } from "./downloadText";
import { rowDelay } from "./motion";
import { useDownload, type DownloadState } from "./useDownload";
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
    <span className={`rounded-full border px-2 py-0.5 text-2xs font-medium whitespace-nowrap ${tones[tone]}`}>
      {children}
    </span>
  );
}

/** What the rows need to download: the one download, and why starting one is off, if it is. */
type Downloads = ReturnType<typeof useDownload> & { blocked: string | null; reasonId: string };

function VersionRow({
  version,
  index,
  newest,
  downloads,
}: {
  version: RemoteVersion;
  index: number;
  newest: boolean;
  downloads: Downloads;
}) {
  const series = version.name.split(".").slice(0, 2).join(".");
  const reduced = useReducedMotion() ?? false;
  const { state, copied, start, cancel, copyPath, blocked, reasonId } = downloads;
  const mine = state.status !== "idle" && state.name === version.name ? state : null;
  // Once a version has downloaded or failed its panel offers the next step, so the row's own button goes.
  const offer = version.runsOnThisMac && (mine === null || mine.status === "cancelled");
  const item = useRef<HTMLLIElement>(null);
  // Changes when this row's controls are swapped, not on progress ticks.
  const stage = mine ? `${mine.status}-${mine.status === "running" ? `${mine.phase}-${mine.cancelling}` : ""}` : "none";

  useEffect(() => {
    // The pressed control is replaced as the download moves on, so focus follows to the one that replaced it.
    const row = item.current;
    const active = document.activeElement;
    if (!row || stage === "none" || (active !== document.body && !row.contains(active))) return;
    const enabled = "[data-primary]:not(:disabled)";
    const target =
      row.querySelector<HTMLElement>(`[data-panel] ${enabled}`) ??
      row.querySelector<HTMLElement>(enabled) ??
      row.querySelector<HTMLElement>("[data-panel]");
    target?.focus();
  }, [stage]);

  return (
    <motion.li
      ref={item}
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.24, ease, delay: rowDelay(index, reduced) }}
      className="group flex flex-col gap-3 px-5 py-3 transition-colors duration-(--duration-fast) ease-(--ease-out) hover:bg-surface/60"
    >
      <div className="flex items-center gap-4">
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
          <span className="font-mono text-2xs text-text-faint">build {version.code}</span>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {newest && <Badge tone="accent">Newest</Badge>}
          {version.beta && <Badge tone="warning">Beta</Badge>}
          {!version.runsOnThisMac && <Badge tone="danger">Won't run on this Mac</Badge>}
          {offer && (
            <span className="ml-2">
              <DownloadButton
                name={version.name}
                disabled={blocked !== null}
                describedBy={blocked === null ? undefined : reasonId}
                onStart={() => start(version.name)}
              />
            </span>
          )}
        </div>
      </div>
      {mine && (
        <DownloadPanel
          state={mine}
          copied={copied}
          onCancel={cancel}
          retry={{
            onRetry: () => start(version.name),
            blocked: blocked !== null,
            describedBy: blocked === null ? undefined : reasonId,
          }}
          onCopy={copyPath}
        />
      )}
    </motion.li>
  );
}

function LoadingState() {
  const reduced = useReducedMotion() ?? false;
  const delay = (row: number) => (reduced ? undefined : `${row * 90}ms`);
  return (
    <motion.div key="loading" {...enter} role="status" aria-label="Loading game versions">
      <ul aria-hidden className="divide-y divide-border">
        {[0, 1, 2, 3, 4].map((row) => (
          <li key={row} className="flex items-center gap-4 px-5 py-3">
            <span
              className="h-10 w-12 animate-pulse rounded-md bg-surface"
              style={{ animationDelay: delay(row) }}
            />
            <span className="flex flex-1 flex-col gap-2">
              <span
                className="h-3.5 w-28 animate-pulse rounded-full bg-surface"
                style={{ animationDelay: delay(row) }}
              />
              <span
                className="h-2.5 w-20 animate-pulse rounded-full bg-surface/70"
                style={{ animationDelay: delay(row) }}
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
        className="grid size-14 place-items-center rounded-full border border-danger/40 bg-danger/10 font-display text-2xl font-bold text-danger shadow-[var(--glow-danger)]"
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
        <code className="mt-2 block rounded-md border border-border bg-bg px-3 py-2 font-mono text-2xs break-words whitespace-pre-wrap text-text-muted select-text">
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
  downloads,
}: {
  state: RemoteVersionsState;
  all: boolean;
  onShowAll: () => void;
  onRetry: () => void;
  downloads: Downloads;
}) {
  if (state.status === "loading") return <LoadingState />;
  if (state.status === "error") return <ErrorState message={state.message} onRetry={onRetry} />;
  if (state.versions.length === 0) return <EmptyState all={all} onShowAll={onShowAll} onRetry={onRetry} />;
  const newestIndex = state.versions.findIndex((version) => !version.beta && version.runsOnThisMac);
  return (
    <ul key={all ? "all" : "mac"} aria-label="Game versions" className="divide-y divide-border">
      {state.versions.map((version, index) => (
        <VersionRow
          key={`${version.name}-${version.code}`}
          version={version}
          index={index}
          newest={index === newestIndex}
          downloads={downloads}
        />
      ))}
    </ul>
  );
}

type Terms = ReturnType<typeof useGoogleTerms>;

/** Why a new download can't start, and the step that unblocks it here, if there is one. */
type Block = { text: string; action: "review" | "retry" | null };

/** Why a new download can't start, or null when it can. Downloads never answer Google Play's terms themselves. */
function downloadBlock(account: GoogleAccountState, terms: Terms, download: DownloadState): Block | null {
  const only = (text: string): Block => ({ text, action: null });
  if (download.status === "running") return only(`${download.name} is downloading. One version downloads at a time.`);
  switch (account.status) {
    case "loading":
      return only("Checking your Google account…");
    case "error":
      return only("Couldn't check the Google account. Retry it in the sidebar.");
    case "signed_out":
      return only("Sign in to download.");
    case "signing_in":
      return only("Finish signing in to Google to download.");
    case "signing_out":
      return only("Signing out of Google.");
    case "signed_in":
      break;
  }
  if (terms.termsRequired) {
    const action = terms.state.status === "required" ? "review" : null;
    return { text: "Accept Google Play's terms to download", action };
  }
  if (terms.state.status === "check_failed") {
    return { text: `Couldn't set up Google Play. ${playFailures[terms.state.kind]}`, action: "retry" };
  }
  return terms.ready ? null : only("Checking Google Play…");
}

function BlockLine({
  block,
  id,
  terms,
  reviewRef,
}: {
  block: Block;
  id: string;
  terms: Terms;
  reviewRef?: Ref<HTMLButtonElement>;
}) {
  const failed = block.action === "retry";
  return (
    <motion.div
      key={block.text}
      {...enter}
      role={failed ? "alert" : undefined}
      className={`flex min-h-11 items-center gap-2.5 border-b border-border px-5 py-1.5 text-xs text-text-muted ${
        failed ? "bg-danger/5" : "bg-warning/5"
      }`}
    >
      <span aria-hidden className={`size-1.5 shrink-0 rounded-full ${failed ? "bg-danger" : "bg-warning"}`} />
      <p id={id} className="min-w-0 flex-1">
        {block.text}
      </p>
      {block.action === "review" && (
        <motion.button
          ref={reviewRef}
          type="button"
          onClick={terms.review}
          whileHover={{ y: -1 }}
          whileTap={{ scale: 0.96 }}
          className={`shrink-0 ${quiet} px-3 py-1 text-xs`}
        >
          Review terms
        </motion.button>
      )}
      {block.action === "retry" && (
        <motion.button
          type="button"
          onClick={terms.retry}
          whileHover={{ y: -1 }}
          whileTap={{ scale: 0.96 }}
          className={`shrink-0 ${quiet} px-3 py-1 text-xs`}
        >
          Retry
        </motion.button>
      )}
    </motion.div>
  );
}

/**
 * Developer-only: App shows it only in builds made with `__BMAC_DEV__` on. The frame owns the account and Play's
 * terms; `terms.ready` is what downloads wait for, false while Google's terms are required and unanswered.
 */
export function GetTheGame({
  account,
  terms,
  reviewRef,
  headingRef,
}: {
  account: GoogleAccountState;
  terms: Terms;
  reviewRef?: Ref<HTMLButtonElement>;
  headingRef?: Ref<HTMLHeadingElement>;
}) {
  const { state, all, setAll, retry } = useRemoteVersions();
  const switchId = useId();
  const download = useDownload();
  const block = downloadBlock(account, terms, download.state);
  const blocked = block?.text ?? null;

  // Google now asks for terms the screen thought were settled. Reading them again (never accepting) reopens the
  // terms screen, and the reason line offers Review terms.
  const { retry: readTermsAgain } = terms;
  useEffect(() => {
    const ended = download.state;
    if (ended.status === "failed" && (ended.kind === "terms_not_accepted" || ended.kind === "terms_changed")) {
      readTermsAgain();
    }
  }, [download.state, readTermsAgain]);
  const downloads: Downloads = { ...download, blocked, reasonId: `${switchId}-download-reason` };
  const count = state.status === "ready" ? state.versions.length : null;
  const offersDownload = state.status === "ready" && state.versions.some((version) => version.runsOnThisMac);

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
          <span className="w-fit rounded-full border border-warning/40 bg-warning/10 px-2.5 py-0.5 text-2xs font-medium tracking-wide text-warning uppercase">
            Developer preview
          </span>
          <h1
            ref={headingRef}
            id={`${switchId}-title`}
            tabIndex={-1}
            className="font-display text-3xl font-semibold tracking-tight outline-none"
          >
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
            <Switch.Thumb className="block size-3.5 translate-x-0.5 rounded-full bg-text-muted shadow-sm transition-transform duration-(--duration-base) ease-(--ease-out) data-[state=checked]:translate-x-(--switch-travel) data-[state=checked]:bg-accent-ink" />
          </Switch.Root>
        </div>
      </header>

      <div className="overflow-hidden rounded-lg border border-border bg-bg-raised shadow-[var(--shadow-raised)]">
        <div className="flex items-center justify-between border-b border-border bg-surface/40 px-5 py-2.5 text-xs">
          <span className="font-medium text-text-muted">{all ? "All versions" : "Releases for this Mac"}</span>
          <span className="font-mono text-text-faint" aria-live="polite">
            {count === null ? "—" : `${count} ${count === 1 ? "version" : "versions"}`}
          </span>
        </div>
        {block && (offersDownload || block.action) && (
          <BlockLine block={block} id={downloads.reasonId} terms={terms} reviewRef={reviewRef} />
        )}
        <ListBody state={state} all={all} onShowAll={() => setAll(true)} onRetry={retry} downloads={downloads} />
        {/* The list's one live region for downloads. Not a status role: the account corner's region is the frame's status. */}
        <p aria-live="polite" aria-atomic="true" data-testid="download-announcer" className="sr-only">
          {downloadAnnouncement(download.state, download.copied)}
        </p>
      </div>
    </motion.section>
  );
}
