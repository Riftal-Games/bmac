import { motion } from "motion/react";
import type { ReactNode } from "react";
import { Spinner } from "../google/Spinner";
import { danger, enter, primary, quiet } from "../google/styles";
import { VERSION_UNUSABLE } from "../library/profileText";
import { downloadFailures, downloadsFolder, formatBytes, type CopyResult } from "./downloadText";
import type { DownloadState, FileProgress } from "./useDownload";

type Ended = Extract<DownloadState, { status: "finished" | "failed" | "cancelled" }>;
type Running = Extract<DownloadState, { status: "running" }>;

const small = "px-3 py-1 text-xs";

export function DownloadButton({
  name,
  disabled,
  describedBy,
  onStart,
}: {
  name: string;
  disabled: boolean;
  describedBy: string | undefined;
  onStart: () => void;
}) {
  return (
    <motion.button
      type="button"
      data-primary
      aria-label={`Download ${name}`}
      aria-describedby={describedBy}
      disabled={disabled}
      onClick={onStart}
      whileHover={disabled ? undefined : { y: -1 }}
      whileTap={disabled ? undefined : { scale: 0.96 }}
      className={`flex items-center gap-1.5 disabled:cursor-not-allowed disabled:opacity-40 disabled:shadow-none ${primary} ${small}`}
    >
      <span aria-hidden>↓</span>
      Download
    </motion.button>
  );
}

function Bar({ label, value, text }: { label: string; value: number | null; text?: string }) {
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={value === null ? undefined : 0}
      aria-valuemax={value === null ? undefined : 100}
      aria-valuenow={value ?? undefined}
      aria-valuetext={text}
      className="relative h-(--progress-height) overflow-hidden rounded-full bg-surface"
    >
      {value === null ? (
        <span className="absolute inset-y-0 w-1/3 animate-indeterminate rounded-full bg-accent/70 motion-reduce:left-0 motion-reduce:w-full motion-reduce:animate-none motion-reduce:opacity-50" />
      ) : (
        <span
          className="block h-full rounded-full bg-accent shadow-[var(--glow-accent)] transition-[width] duration-(--duration-base) ease-(--ease-out)"
          style={{ width: `${value}%` }}
        />
      )}
    </div>
  );
}

function percent({ done, total }: FileProgress): number {
  return total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0;
}

function Progress({ state, onCancel }: { state: Running; onCancel: () => void }) {
  return (
    <div className="flex flex-col gap-3">
      {state.phase === "starting" && (
        <span className="flex items-center gap-2 text-xs text-text-muted">
          <Spinner /> Asking Google Play for the files…
        </span>
      )}
      {state.phase !== "extracting" &&
        state.files.map((file) => (
          <div key={file.file} className="flex flex-col gap-1.5">
            <span className="flex items-baseline justify-between gap-3 font-mono text-2xs">
              <span className="truncate text-text">{file.file}</span>
              <span className="shrink-0 text-text-faint">
                {formatBytes(file.done)} / {formatBytes(file.total)}
              </span>
            </span>
            <Bar
              label={file.file}
              value={percent(file)}
              text={`${formatBytes(file.done)} of ${formatBytes(file.total)}`}
            />
          </div>
        ))}
      {state.phase === "extracting" ? (
        <div className="flex flex-col gap-1.5">
          <span className="text-xs text-text-muted">Unpacking the game files. Almost done.</span>
          <Bar label="Unpacking the game files" value={null} />
        </div>
      ) : (
        <motion.button
          type="button"
          data-primary
          aria-label={state.cancelling ? "Cancelling download" : "Cancel download"}
          disabled={state.cancelling}
          onClick={onCancel}
          whileTap={state.cancelling ? undefined : { scale: 0.96 }}
          className={`flex items-center gap-1.5 self-end disabled:cursor-progress disabled:opacity-70 ${quiet} ${small}`}
        >
          {state.cancelling && <Spinner />}
          {state.cancelling ? "Cancelling…" : "Cancel"}
        </motion.button>
      )}
    </div>
  );
}

function Outcome({
  tone,
  icon,
  title,
  children,
}: {
  tone: "accent" | "warning" | "danger" | "muted";
  icon: string;
  title: string;
  children?: ReactNode;
}) {
  const marks = {
    accent: "bg-accent/15 text-accent",
    warning: "bg-warning/15 text-warning",
    danger: "bg-danger/15 text-danger shadow-[var(--glow-danger)]",
    muted: "bg-surface text-text-faint",
  };
  return (
    <div className="flex gap-3">
      <span aria-hidden className={`grid size-6 shrink-0 place-items-center rounded-full text-xs font-bold ${marks[tone]}`}>
        {icon}
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-2 text-sm">
        <span className="font-semibold text-text">{title}</span>
        {children}
      </div>
    </div>
  );
}

/** Why Retry is off, as for the Download buttons: `blocked` names the element that says why. */
type Retry = { onRetry: () => void; blocked: boolean; describedBy: string | undefined };

function Ending({ state, copied, retry, onCopy }: { state: Ended; copied: CopyResult; retry: Retry; onCopy: () => void }) {
  if (state.status === "cancelled") {
    return (
      <Outcome tone="muted" icon="–" title="Download cancelled">
        <span className="text-text-muted">The part already downloaded is kept, so the next download resumes it.</span>
      </Outcome>
    );
  }
  // Shown only once the installed list says the version isn't there; one that is needs no panel.
  if (state.status === "failed" && state.kind === "already_installed") {
    return (
      <Outcome tone="danger" icon="!" title={VERSION_UNUSABLE} />
    );
  }
  if (state.status === "failed") {
    const failure = downloadFailures[state.kind];
    return (
      <Outcome tone="danger" icon="!" title={failure.title}>
        <span className="text-text-muted">{failure.body}</span>
        <motion.button
          type="button"
          data-primary
          aria-label="Retry download"
          aria-describedby={retry.describedBy}
          disabled={retry.blocked}
          onClick={retry.onRetry}
          whileHover={retry.blocked ? undefined : { y: -1 }}
          whileTap={retry.blocked ? undefined : { scale: 0.96 }}
          className={`self-start disabled:cursor-not-allowed disabled:opacity-40 ${danger} ${small}`}
        >
          Retry
        </motion.button>
      </Outcome>
    );
  }
  const folder = downloadsFolder(state.path, state.name);
  const files = state.apksLeft === 1 ? "1 downloaded APK file" : `${state.apksLeft} downloaded APK files`;
  return (
    <Outcome tone="accent" icon="✓" title="Downloaded">
      <span className="flex items-center gap-2">
        <code className="min-w-0 flex-1 rounded-md border border-border bg-bg px-2.5 py-1.5 font-mono text-2xs break-all text-text-muted select-text">
          {state.path}
        </code>
        <motion.button
          type="button"
          data-primary
          onClick={onCopy}
          whileTap={{ scale: 0.96 }}
          className={`flex shrink-0 items-center gap-1.5 ${quiet} ${small}`}
        >
          <span aria-hidden className={copied === "copied" ? "text-accent" : undefined}>
            {copied === "copied" ? "✓" : "⧉"}
          </span>
          Copy path
        </motion.button>
      </span>
      {copied === "failed" && (
        <span className="text-xs text-danger">Couldn't copy. Select the path and copy it by hand.</span>
      )}
      {state.apksLeft > 0 && (
        <span className="rounded-md border border-warning/30 bg-warning/5 px-3 py-2 text-xs text-text-muted">
          {files} could not be deleted after unpacking. They take up space and can be removed by hand from{" "}
          {folder ? <span className="font-mono text-text select-text">{folder}</span> : "bmac's downloads folder"}.
        </span>
      )}
    </Outcome>
  );
}

const panel = "rounded-md border border-border bg-bg/60 px-4 py-3 outline-none";

/** A running download's progress with Cancel, for a place that shows no ending. */
export function DownloadProgress({ state, onCancel }: { state: Running; onCancel: () => void }) {
  return (
    <motion.div {...enter} data-panel tabIndex={-1} className={panel}>
      <Progress state={state} onCancel={onCancel} />
    </motion.div>
  );
}

/** The download panel under a version's row: progress while it runs, then how it ended. */
export function DownloadPanel({
  state,
  copied,
  onCancel,
  retry,
  onCopy,
}: {
  state: Running | Ended;
  copied: CopyResult;
  onCancel: () => void;
  retry: Retry;
  onCopy: () => void;
}) {
  return (
    <motion.div
      {...enter}
      data-panel
      tabIndex={-1}
      className={panel}
    >
      {state.status === "running" ? (
        <Progress state={state} onCancel={onCancel} />
      ) : (
        <Ending state={state} copied={copied} retry={retry} onCopy={onCopy} />
      )}
    </motion.div>
  );
}
