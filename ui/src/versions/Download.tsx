import { motion } from "motion/react";
import { useId, type Ref } from "react";
import { Spinner } from "../google/Spinner";
import { ease, focusRing } from "../library/motion";
import { fileLabel, overall, progressText } from "./downloadText";
import type { DownloadState } from "./useDownload";

type Running = Extract<DownloadState, { status: "running" }>;

function Bar({ labelledBy, value, text }: { labelledBy: string; value: number | null; text: string | undefined }) {
  return (
    <div
      role="progressbar"
      aria-labelledby={labelledBy}
      aria-valuemin={value === null ? undefined : 0}
      aria-valuemax={value === null ? undefined : 100}
      aria-valuenow={value ?? undefined}
      aria-valuetext={value === null ? undefined : text}
      className="relative h-(--progress-height) overflow-hidden rounded-full bg-border"
    >
      {value === null ? (
        <span className="absolute inset-y-0 w-1/3 animate-indeterminate rounded-full bg-accent/70 motion-reduce:left-0 motion-reduce:w-full motion-reduce:animate-none motion-reduce:opacity-50" />
      ) : (
        <span
          className="block h-full rounded-full bg-accent shadow-[var(--glow-accent)] transition-[width] duration-(--duration-slow) ease-(--ease-out) motion-reduce:transition-none"
          style={{ width: `${value}%` }}
        />
      )}
    </div>
  );
}

const cancelButton = `flex h-(--control-height) shrink-0 items-center gap-2 rounded-md border border-border px-4 text-sm font-medium text-text transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface aria-disabled:cursor-progress aria-disabled:text-text-muted aria-disabled:hover:border-border aria-disabled:hover:bg-transparent ${focusRing}`;

// A new file's name slides in over the last one's place.
const appear = {
  initial: { opacity: 0, y: 3 },
  animate: { opacity: 1, y: 0 },
  transition: { duration: 0.18, ease },
};

/**
 * A running download in A2's card, in the main action's place: one bar for the whole version, the file being fetched
 * now, and Cancel. The bar is busy until the plan gives a measured total, and again while the files unpack, which
 * always finishes and so has no Cancel.
 */
export function DownloadCard({
  state,
  onCancel,
  cancelRef,
}: {
  state: Running;
  onCancel: () => void;
  cancelRef?: Ref<HTMLButtonElement>;
}) {
  const titleId = useId();
  const { done, total } = overall(state.files, state.planned);
  const text = state.phase === "downloading" && total > 0 ? progressText(done, total) : undefined;
  // Only a plan gives a measured total; the bytes of the files seen so far show as text over a busy bar.
  const measured = text !== undefined && state.planned !== null;
  const label = state.phase === "extracting" || state.current === null ? null : fileLabel(state.current);
  return (
    <motion.section
      data-testid="download-card"
      tabIndex={-1}
      initial={{ opacity: 0, y: -6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.26, ease }}
      className={`flex flex-col gap-3 rounded-lg border border-border bg-bg-raised px-6 pt-5 pb-3 shadow-[var(--shadow-raised)] ${focusRing}`}
    >
      <div className="flex items-baseline justify-between gap-4">
        <h2 id={titleId} className="truncate text-base font-semibold">
          Downloading {state.name}
        </h2>
        {text && (
          <motion.span {...appear} className="shrink-0 text-sm whitespace-nowrap text-text tabular-nums">
            {text}
          </motion.span>
        )}
      </div>
      <Bar labelledBy={titleId} value={measured ? state.shown : null} text={text} />
      <div className="flex min-h-(--control-height) items-center gap-2">
        <span className="min-w-0 flex-1 overflow-hidden text-[13px] text-text-muted">
          {label !== null && (
            <motion.span key={label} {...appear} data-current-file className="block truncate">
              {label}
            </motion.span>
          )}
        </span>
        {state.phase !== "extracting" && (
          <motion.button
            ref={cancelRef}
            type="button"
            aria-label={state.cancelling ? "Cancelling download" : "Cancel download"}
            aria-disabled={state.cancelling || undefined}
            onClick={() => {
              if (!state.cancelling) onCancel();
            }}
            whileTap={state.cancelling ? undefined : { scale: 0.97 }}
            className={cancelButton}
          >
            {state.cancelling && <Spinner />}
            {state.cancelling ? "Cancelling…" : "Cancel"}
          </motion.button>
        )}
      </div>
    </motion.section>
  );
}
