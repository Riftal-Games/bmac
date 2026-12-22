import { motion } from "motion/react";
import { DropdownMenu } from "radix-ui";
import { useId, type ReactNode } from "react";
import { ease, focusRing } from "./motion";

/** The classes of a "…" button that opens a menu. */
export const menuTrigger = `flex size-(--control-height) shrink-0 items-center justify-center rounded-sm text-text-muted transition-[background-color,color,scale] duration-(--duration-fast) ease-(--ease-out) hover:bg-surface/60 hover:text-text active:scale-[0.94] data-[state=open]:bg-surface data-[state=open]:text-text ${focusRing}`;

const item =
  "group flex min-h-(--control-height) cursor-default items-center gap-2.5 rounded-sm px-3 text-sm text-text outline-none transition-colors duration-(--duration-fast) ease-(--ease-out) data-highlighted:bg-surface-strong aria-disabled:text-text-muted";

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
  onSelect,
}: {
  icon: ReactNode;
  label: string;
  /** Why the item is off, shown under its label. */
  reason?: string;
  tone?: "normal" | "danger";
  disabled?: boolean;
  /**
   * Keeps a disabled item in the keyboard's reach, so its reason is read out. A menu whose only item is off has
   * nothing else to focus.
   */
  focusableWhenOff?: boolean;
  onSelect: () => void;
}) {
  const id = useId();
  const held = disabled && focusableWhenOff;
  return (
    <DropdownMenu.Item
      disabled={disabled && !focusableWhenOff}
      aria-disabled={disabled || undefined}
      onSelect={(event) => {
        if (held) event.preventDefault();
        else onSelect();
      }}
      aria-labelledby={`${id}-label`}
      aria-describedby={reason ? `${id}-reason` : undefined}
      className={`${item} ${tone === "danger" && !disabled ? "data-highlighted:text-danger" : ""}`}
    >
      <span
        className={`flex transition-colors duration-(--duration-fast) ease-(--ease-out) ${
          disabled ? "text-text-faint" : "text-text-muted group-data-highlighted:text-current"
        }`}
      >
        {icon}
      </span>
      <span className="flex min-w-0 flex-col py-2">
        <span id={`${id}-label`}>{label}</span>
        {reason && (
          <span id={`${id}-reason`} className="text-xs text-text-faint">
            {reason}
          </span>
        )}
      </span>
    </DropdownMenu.Item>
  );
}
