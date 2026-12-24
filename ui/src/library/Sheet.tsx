import { AnimatePresence, motion } from "motion/react";
import { Dialog } from "radix-ui";
import type { ReactNode, RefObject } from "react";
import { ease, focusRing } from "./motion";

export const fieldLabel = "text-[13px] font-medium text-text-muted";
export const quiet = `flex h-12 shrink-0 items-center justify-center rounded-md border border-border px-4 text-sm font-medium text-text transition-[background-color,border-color,scale] duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-60 ${focusRing}`;
export const primary = `flex h-12 shrink-0 items-center justify-center gap-2.5 rounded-md bg-accent px-7 text-[15px] font-semibold whitespace-nowrap text-accent-ink shadow-[var(--glow-accent)] transition-[background-color,color,box-shadow,translate,scale] duration-(--duration-fast) ease-(--ease-out) hover:-translate-y-px hover:bg-accent-strong active:translate-y-0 active:scale-[0.98] aria-busy:cursor-progress aria-disabled:cursor-not-allowed aria-disabled:translate-y-0 aria-disabled:scale-100 aria-disabled:bg-surface aria-disabled:text-text-muted aria-disabled:shadow-none ${focusRing}`;
// Hover darkens the fill: a stronger one takes the label under 4.5 to 1.
export const danger = `flex h-12 shrink-0 items-center justify-center gap-2.5 rounded-md border border-danger/45 bg-danger/12 px-6 text-[15px] font-semibold whitespace-nowrap text-danger transition-[background-color,border-color,box-shadow,scale] duration-(--duration-fast) ease-(--ease-out) hover:border-danger/80 hover:bg-danger/6 hover:shadow-[var(--glow-danger)] active:scale-[0.98] aria-busy:cursor-progress focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-danger`;

/** A short line under a field: muted for a hint, danger with a dot for a problem. */
export function Note({ id, tone, children }: { id?: string; tone: "muted" | "danger"; children: string }) {
  return (
    <motion.span
      key={children}
      id={id}
      initial={{ opacity: 0, y: -3 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.18, ease }}
      className={`flex items-center gap-2 text-[13px] ${tone === "danger" ? "text-danger" : "text-text-muted"}`}
    >
      {tone === "danger" && <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-danger" />}
      {children}
    </motion.span>
  );
}

/** A sheet's one line when its call fails. */
export function FailureLine({ children }: { children: string }) {
  return (
    <motion.p
      key={children}
      role="alert"
      initial={{ opacity: 0, y: -4 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.22, ease }}
      className="flex items-center gap-2 text-sm text-danger"
    >
      <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-danger shadow-[var(--glow-danger)]" />
      {children}
    </motion.p>
  );
}

/**
 * A profile's name field. `problem` is the reason `nameProblem` gives for its value, or null. An empty name is
 * only a hint; anything else wrong marks the field.
 */
export function NameField({
  id,
  reasonId,
  value,
  problem,
  readOnly,
  inputRef,
  onChange,
}: {
  id: string;
  reasonId: string;
  value: string;
  problem: string | null;
  readOnly: boolean;
  inputRef: RefObject<HTMLInputElement | null>;
  onChange: (value: string) => void;
}) {
  const invalid = problem !== null && value.trim() !== "";
  return (
    <div className="flex flex-col gap-1.5">
      <label htmlFor={id} className={fieldLabel}>
        Name
      </label>
      <input
        ref={inputRef}
        id={id}
        type="text"
        value={value}
        placeholder="Profile name"
        autoComplete="off"
        spellCheck={false}
        readOnly={readOnly}
        aria-invalid={invalid || undefined}
        aria-describedby={problem ? reasonId : undefined}
        onChange={(event) => onChange(event.target.value)}
        className={`h-12 rounded-md border bg-bg px-3.5 text-[15px] text-text transition-[border-color,background-color] duration-(--duration-fast) ease-(--ease-out) select-text placeholder:text-text-muted hover:border-text-faint focus:border-accent/60 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent ${
          invalid ? "border-danger/60" : "border-border"
        }`}
      />
      <AnimatePresence initial={false}>
        {problem && (
          <Note id={reasonId} tone={value.trim() === "" ? "muted" : "danger"}>
            {problem}
          </Note>
        )}
      </AnimatePresence>
    </div>
  );
}

/**
 * A centred sheet over the dimmed frame. It ignores requests to close while `busy` holds, so a running call keeps it
 * open; `onClosed` runs as it closes, to put focus where it belongs.
 */
export function Sheet({
  open,
  onOpenChange,
  title,
  busy,
  onOpened,
  onClosed,
  width = "w-110",
  children,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  busy: RefObject<boolean>;
  /** Puts focus on the sheet's first field as it opens. */
  onOpened: () => void;
  onClosed: () => void;
  width?: string;
  children: ReactNode;
}) {
  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        if (next || !busy.current) onOpenChange(next);
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay asChild>
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: 0.2 }}
            className="fixed inset-0 z-40 bg-bg/70 backdrop-blur-sm"
          />
        </Dialog.Overlay>
        <Dialog.Content
          asChild
          aria-describedby={undefined}
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            onOpened();
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            onClosed();
          }}
        >
          <motion.div
            initial={{ opacity: 0, y: 10, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            transition={{ duration: 0.26, ease }}
            className={`fixed top-1/2 left-1/2 z-50 flex ${width} max-w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col gap-5 rounded-lg border border-border bg-bg-raised p-6 shadow-[var(--shadow-popover)]`}
          >
            <Dialog.Title className="text-xl font-semibold tracking-tight">{title}</Dialog.Title>
            {children}
          </motion.div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
