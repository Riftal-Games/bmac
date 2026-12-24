import { motion } from "motion/react";
import { DropdownMenu } from "radix-ui";
import { useId, type ReactNode } from "react";
import { Spinner } from "../google/Spinner";
import { ease, focusRing } from "./motion";

/** The classes of a "…" button that opens a menu. */
export const menuTrigger = `flex size-(--control-height) shrink-0 items-center justify-center rounded-sm text-text-muted transition-[background-color,color,scale] duration-(--duration-fast) ease-(--ease-out) hover:bg-surface/60 hover:text-text active:scale-[0.94] data-[state=open]:bg-surface data-[state=open]:text-text ${focusRing}`;

const item =
  "group flex min-h-(--control-height) cursor-default items-center gap-2.5 rounded-sm px-3 text-sm text-text outline-none transition-colors duration-(--duration-fast) ease-(--ease-out) aria-disabled:text-text-muted aria-busy:cursor-progress";

/** A menu's raised panel, under or over its trigger. */
export function MenuContent({
  align,
  onCloseAutoFocus,
  children,
}: {
  align: "start" | "end";
  onCloseAutoFocus?: (event: Event) => void;
  children: ReactNode;
}) {
  return (
    <DropdownMenu.Portal>
      <DropdownMenu.Content asChild align={align} sideOffset={6} onCloseAutoFocus={onCloseAutoFocus}>
        <motion.div
          initial={{ opacity: 0, y: -4, scale: 0.98 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          transition={{ duration: 0.18, ease }}
          className="z-30 flex w-60 origin-(--radix-dropdown-menu-content-transform-origin) flex-col gap-0.5 rounded-md border border-border bg-surface p-1.5 shadow-[var(--shadow-popover)]"
        >
          {children}
        </motion.div>
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  );
}

export function MenuItem({
  icon,
  label,
  reason,
  tone = "normal",
  disabled = false,
  focusableWhenOff = false,
  busy = false,
  keepOpen = false,
  onSelect,
}: {
  icon: ReactNode;
  label: string;
  /** Why the item is off, shown under its label. */
  reason?: string;
  tone?: "normal" | "danger";
  disabled?: boolean;
  /**
   * Keeps a disabled item in the keyboard's reach: the arrows skip it otherwise, so its reason is never read out, and
   * a menu whose only item is off has nothing to focus.
   */
  focusableWhenOff?: boolean;
  /** The item's call is running: it spins, takes no press and stays in the keyboard's reach. */
  busy?: boolean;
  /** Leaves the menu open after the item is chosen. */
  keepOpen?: boolean;
  onSelect: () => void;
}) {
  const id = useId();
  const off = disabled || busy;
  const held = busy || (disabled && focusableWhenOff);
  return (
    <DropdownMenu.Item
      disabled={off && !held}
      aria-disabled={off || undefined}
      // Radix marks only the items it disables; an off item the arrows still reach carries the same mark.
      data-disabled={off ? "" : undefined}
      aria-busy={busy || undefined}
      onSelect={(event) => {
        if (held || keepOpen) event.preventDefault();
        if (!held) onSelect();
      }}
      aria-labelledby={`${id}-label`}
      aria-describedby={reason ? `${id}-reason` : undefined}
      // The danger colour is under 4.5 to 1 on the usual highlight, so its highlight is darker than the menu instead.
      className={`${item} ${
        tone === "danger" && !off
          ? "data-highlighted:bg-bg-raised data-highlighted:text-danger"
          : "data-highlighted:bg-surface-strong"
      }`}
    >
      <span
        className={`flex transition-colors duration-(--duration-fast) ease-(--ease-out) ${
          off ? "text-text-faint" : "text-text-muted group-data-highlighted:text-current"
        }`}
      >
        {busy ? (
          <span className="flex size-4 items-center justify-center">
            <Spinner />
          </span>
        ) : (
          icon
        )}
      </span>
      <span className="flex min-w-0 flex-col py-2">
        <span id={`${id}-label`}>{label}</span>
        {reason && (
          <span id={`${id}-reason`} className="text-xs text-text-muted">
            {reason}
          </span>
        )}
      </span>
    </DropdownMenu.Item>
  );
}
