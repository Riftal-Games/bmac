import { motion } from "motion/react";
import type { Ref } from "react";
import { Spinner } from "../google/Spinner";
import { ImportIcon } from "./icons";
import { focusRing } from "./motion";

/** A button that opens a panel to import from. It stays focusable while it is off. */
export function ImportButton({
  label,
  busy,
  off,
  describedBy,
  onPress,
  buttonRef,
}: {
  label: string;
  /** Whether its own import runs. */
  busy: boolean;
  off: boolean;
  describedBy: string | undefined;
  onPress: () => void;
  buttonRef?: Ref<HTMLButtonElement>;
}) {
  return (
    <motion.button
      ref={buttonRef}
      type="button"
      aria-disabled={off || undefined}
      aria-busy={busy || undefined}
      aria-describedby={describedBy}
      onClick={onPress}
      whileTap={off ? undefined : { scale: 0.97 }}
      className={`flex h-(--control-height) shrink-0 items-center gap-2 rounded-md border border-border px-4 text-sm font-medium text-text transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface aria-disabled:text-text-muted aria-disabled:hover:border-border aria-disabled:hover:bg-transparent ${
        busy ? "cursor-progress" : "aria-disabled:cursor-not-allowed"
      } ${focusRing}`}
    >
      {busy ? (
        <span aria-hidden className="flex size-4 items-center justify-center">
          <Spinner />
        </span>
      ) : (
        <ImportIcon />
      )}
      {label}
    </motion.button>
  );
}
