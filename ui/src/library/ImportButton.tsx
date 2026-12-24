import { motion } from "motion/react";
import { DropdownMenu } from "radix-ui";
import { useState, type ReactNode, type Ref } from "react";
import { Spinner } from "../google/Spinner";
import { ImportIcon } from "./icons";
import { MenuContent } from "./menu";
import { focusRing } from "./motion";

const look = (busy: boolean) =>
  `flex h-(--control-height) shrink-0 items-center gap-2 rounded-md border border-border px-4 text-sm font-medium text-text duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface aria-disabled:text-text-muted aria-disabled:hover:border-border aria-disabled:hover:bg-transparent ${
    busy ? "cursor-progress" : "aria-disabled:cursor-not-allowed"
  } ${focusRing}`;

function Face({ label, busy }: { label: string; busy: boolean }) {
  return (
    <>
      {busy ? (
        <span aria-hidden className="flex size-4 items-center justify-center">
          <Spinner />
        </span>
      ) : (
        <ImportIcon />
      )}
      {label}
    </>
  );
}

type Look = {
  label: string;
  /** Whether its own import runs. */
  busy: boolean;
  off: boolean;
  describedBy: string | undefined;
  buttonRef?: Ref<HTMLButtonElement>;
};

/** A button that opens a panel to import from. It stays focusable while it is off. */
export function ImportButton({ label, busy, off, describedBy, onPress, buttonRef }: Look & { onPress: () => void }) {
  return (
    <motion.button
      ref={buttonRef}
      type="button"
      aria-disabled={off || undefined}
      aria-busy={busy || undefined}
      aria-describedby={describedBy}
      onClick={onPress}
      whileTap={off ? undefined : { scale: 0.97 }}
      className={`transition-colors ${look(busy)}`}
    >
      <Face label={label} busy={busy} />
    </motion.button>
  );
}

/**
 * {@link ImportButton} with a menu of what to import from, given as `children`. It stays focusable while it is off,
 * and opens nothing then. `onClose` runs as the player dismisses the menu, not as a choice starts an import: Radix
 * draws that choice before it closes the menu, which by then is off and closed.
 */
export function ImportMenuButton({
  label,
  busy,
  off,
  describedBy,
  buttonRef,
  onClose,
  children,
}: Look & { onClose: () => void; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  // Work that starts elsewhere closes the menu for good, not until the work ends.
  if (open && off) setOpen(false);
  return (
    <DropdownMenu.Root
      open={open && !off}
      onOpenChange={(next) => {
        setOpen(next && !off);
        if (!next) onClose();
      }}
    >
      {/* A plain button: motion's tap gesture sends its own pointerdown on Enter, so the menu would toggle twice. */}
      <DropdownMenu.Trigger asChild>
        <button
          ref={buttonRef}
          type="button"
          data-import-menu
          aria-disabled={off || undefined}
          aria-busy={busy || undefined}
          aria-describedby={describedBy}
          className={`transition-[background-color,border-color,color,scale] data-[state=open]:border-text-faint data-[state=open]:bg-surface ${
            off ? "" : "active:scale-[0.97] motion-reduce:active:scale-100"
          } ${look(busy)}`}
        >
          <Face label={label} busy={busy} />
        </button>
      </DropdownMenu.Trigger>
      <MenuContent align="end">{children}</MenuContent>
    </DropdownMenu.Root>
  );
}
