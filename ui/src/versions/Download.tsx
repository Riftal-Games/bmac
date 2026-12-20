import { motion } from "motion/react";
import { Spinner } from "../google/Spinner";
import { enter, quiet } from "../google/styles";
import { fileRows, formatBytes, type FileRow } from "./downloadText";
import type { DownloadState } from "./useDownload";

type Running = Extract<DownloadState, { status: "running" }>;

const small = "px-3 py-1 text-xs";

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

function percent({ done, total }: FileRow): number {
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
        fileRows(state.files).map((row) => (
          <div key={row.key} className="flex flex-col gap-1.5">
            <span className="flex items-baseline justify-between gap-3 font-mono text-2xs">
              <span className="truncate text-text">{row.label}</span>
              <span className="shrink-0 text-text-faint">
                {formatBytes(row.done)} / {formatBytes(row.total)}
              </span>
            </span>
            <Bar
              label={row.label}
              value={percent(row)}
              text={`${formatBytes(row.done)} of ${formatBytes(row.total)}`}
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

const panel = "rounded-md border border-border bg-bg/60 px-4 py-3 outline-none";

/** A running download's progress with Cancel, under the profile header. */
export function DownloadProgress({ state, onCancel }: { state: Running; onCancel: () => void }) {
  return (
    <motion.div {...enter} data-panel tabIndex={-1} className={panel}>
      <Progress state={state} onCancel={onCancel} />
    </motion.div>
  );
}
