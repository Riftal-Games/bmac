import { motion } from "motion/react";
import { AlertDialog } from "radix-ui";
import { Spinner } from "../google/Spinner";
import { ease } from "./motion";
import { DELETE } from "./profileText";
import { danger, quiet } from "./Sheet";

/**
 * A delete confirmation: the question, Cancel and Delete, and `warning` under the question when given, which is
 * also read out with it. Open while `question` is a string. While
 * `deleting` it stays open whatever is pressed. `off` marks Delete unavailable; the owner then ignores `onConfirm`.
 * `onClosed` runs as it closes, to put focus where it belongs.
 */
export function ConfirmDelete({
  question,
  warning,
  deleting,
  off = false,
  onConfirm,
  onCancel,
  onClosed,
}: {
  question: string | null;
  warning?: string;
  deleting: boolean;
  off?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
  onClosed: () => void;
}) {
  return (
    <AlertDialog.Root
      open={question !== null}
      onOpenChange={(open) => {
        if (!open && !deleting) onCancel();
      }}
    >
      <AlertDialog.Portal>
        <AlertDialog.Overlay asChild>
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: 0.2 }}
            className="fixed inset-0 z-40 bg-bg/70 backdrop-blur-sm"
          />
        </AlertDialog.Overlay>
        <AlertDialog.Content
          asChild
          onEscapeKeyDown={(event) => {
            if (deleting) event.preventDefault();
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            onClosed();
          }}
        >
          <motion.div
            // A click counted past the first that lands here began as a double click elsewhere, or repeats one
            // already taken. A key's click counts none.
            onClickCapture={(event) => {
              if (event.detail <= 1) return;
              event.preventDefault();
              event.stopPropagation();
            }}
            initial={{ opacity: 0, y: 8, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            transition={{ duration: 0.24, ease }}
            className="fixed top-1/2 left-1/2 z-50 flex w-96 max-w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col gap-6 rounded-lg border border-border bg-bg-raised p-6 shadow-[var(--shadow-popover)]"
          >
            <div className="flex flex-col gap-3">
              <AlertDialog.Title className="text-xl font-semibold tracking-tight break-words">{question}</AlertDialog.Title>
              {warning !== undefined && (
                <AlertDialog.Description className="flex items-baseline gap-2 text-[15px] leading-snug text-warning">
                  <span aria-hidden className="size-1.5 shrink-0 -translate-y-0.5 rounded-full bg-warning" />
                  {warning}
                </AlertDialog.Description>
              )}
            </div>
            <div className="flex justify-end gap-2">
              <AlertDialog.Cancel className={quiet} disabled={deleting}>
                Cancel
              </AlertDialog.Cancel>
              <AlertDialog.Action
                onClick={(event) => {
                  // The dialog closes itself on a press otherwise, before the call has answered.
                  event.preventDefault();
                  onConfirm();
                }}
                aria-busy={deleting || undefined}
                aria-disabled={off || undefined}
                className={`${danger} aria-disabled:cursor-not-allowed aria-disabled:border-border aria-disabled:bg-transparent aria-disabled:text-text-muted aria-disabled:hover:border-border aria-disabled:hover:bg-transparent aria-disabled:hover:shadow-none`}
              >
                {deleting && <Spinner />}
                {DELETE}
              </AlertDialog.Action>
            </div>
          </motion.div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}
