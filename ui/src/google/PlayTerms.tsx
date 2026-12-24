import { motion } from "motion/react";
import { Dialog } from "radix-ui";
import { useEffect, useId, useRef } from "react";
import { playFailures } from "./playText";
import { Spinner } from "./Spinner";
import { ease, enter, focusRing, primary, quiet } from "./styles";
import type { useGoogleTerms } from "./useGoogleTerms";

type Terms = ReturnType<typeof useGoogleTerms>;

function TermsText({ paragraphs, unshownId }: { paragraphs: string[][] | null; unshownId: string }) {
  if (paragraphs === null) {
    return (
      <div aria-hidden className="flex flex-col gap-2.5">
        <span className="text-xs text-text-faint">Loading Google's terms…</span>
        {[0, 1, 2, 3].map((line) => (
          <span
            key={line}
            className="h-3 animate-pulse rounded-full bg-surface"
            style={{ width: `${92 - line * 14}%`, animationDelay: `${line * 90}ms` }}
          />
        ))}
      </div>
    );
  }
  if (paragraphs.length === 0) {
    return (
      <p id={unshownId} className="flex items-start gap-2.5 text-warning">
        <span aria-hidden className="font-bold">
          !
        </span>
        Couldn't show Google's terms, so they can't be accepted.
      </p>
    );
  }
  // Lines keep the spacing Google sent: plain-text terms are shown exactly as received.
  return paragraphs.map((lines, index) => (
    <p key={index} className="whitespace-pre-wrap">
      {lines.join("\n")}
    </p>
  ));
}

function Notice({ tone, title, children }: { tone: "warning" | "danger"; title: string; children: string }) {
  const titleId = useId();
  const tones = { warning: "border-warning/40 bg-warning/10", danger: "border-danger/40 bg-danger/10" };
  return (
    <motion.div
      {...enter}
      role="alert"
      aria-labelledby={titleId}
      className={`flex flex-col gap-0.5 rounded-md border px-4 py-2.5 text-sm ${tones[tone]}`}
    >
      <span id={titleId} className={`font-semibold ${tone === "danger" ? "text-danger" : "text-warning"}`}>
        {title}
      </span>
      <span className="text-text-muted">{children}</span>
    </motion.div>
  );
}

/**
 * The terms screen. Accept is the only control that accepts anything; Not now, Escape, the close button and a click
 * outside only close it. Focus starts on the terms text, never on Accept, so a stray Enter accepts nothing.
 */
export function PlayTermsDialog({ terms, onClosed }: { terms: Terms; onClosed: () => void }) {
  const { state, open, accept, dismiss } = terms;
  const text = useRef<HTMLDivElement>(null);
  const required = state.status === "required" ? state : null;
  const content = required?.content ?? null;
  const changed = required?.changed ?? (state.status === "checking" && state.changed);
  const accepting = required?.accepting ?? false;
  const paragraphs = required?.paragraphs ?? null;
  const unshownId = useId();
  const unshown = paragraphs !== null && paragraphs.length === 0;
  const canAccept = required !== null && !accepting && required.paragraphs.length > 0;

  useEffect(() => {
    // New terms replace the ones the user was reading, so reading starts again from their top.
    if (changed && content !== null) text.current?.focus();
  }, [changed, content]);

  return (
    <Dialog.Root open={open} onOpenChange={(next) => !next && dismiss()}>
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
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            text.current?.focus();
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            onClosed();
          }}
        >
          <motion.div
            initial={{ opacity: 0, y: 10, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            transition={{ duration: 0.28, ease }}
            className="fixed top-1/2 left-1/2 z-50 flex max-h-[85vh] w-[34rem] max-w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col gap-4 rounded-lg border border-border bg-bg-raised p-6 shadow-[var(--shadow-raised)]"
          >
            <div className="flex items-start gap-4">
              <span
                aria-hidden
                className="grid size-10 shrink-0 place-items-center rounded-md border border-accent/30 bg-accent/10 font-display text-lg font-bold text-accent"
              >
                ▶
              </span>
              <div className="flex min-w-0 flex-1 flex-col gap-1">
                <Dialog.Title className="font-display text-lg font-semibold tracking-tight">
                  Accept Google Play's terms
                </Dialog.Title>
                <Dialog.Description className="text-sm text-text-muted">
                  Read them, then accept.
                </Dialog.Description>
              </div>
              <Dialog.Close
                aria-label="Close"
                className={`grid size-(--control-height) shrink-0 place-items-center rounded-full text-text-muted transition-colors duration-(--duration-fast) ease-(--ease-out) hover:bg-surface hover:text-text ${focusRing}`}
              >
                <span aria-hidden>✕</span>
              </Dialog.Close>
            </div>

            {/* News until the player accepts again. It and a failure together push the buttons out of a small window. */}
            {changed && !accepting && !required?.failure && (
              <Notice tone="warning" title="Google changed its terms">
                Read the new terms, then accept again.
              </Notice>
            )}

            <div
              ref={text}
              role="region"
              aria-label="Terms from Google"
              aria-busy={content === null}
              tabIndex={0}
              className={`min-h-28 overflow-y-auto rounded-md border border-border bg-bg px-4 py-3 text-sm leading-relaxed text-text-muted select-text [&>p+p]:mt-3 ${focusRing}`}
            >
              <TermsText paragraphs={paragraphs} unshownId={unshownId} />
            </div>

            {required?.failure && (
              <Notice tone="danger" title="Couldn't accept the terms">
                {playFailures[required.failure]}
              </Notice>
            )}

            <div className="flex justify-end">
              <div className="flex gap-2">
                <Dialog.Close className={quiet}>Not now</Dialog.Close>
                <motion.button
                  type="button"
                  aria-disabled={!canAccept}
                  aria-describedby={unshown ? unshownId : undefined}
                  onClick={canAccept ? accept : undefined}
                  whileHover={canAccept ? { y: -1 } : undefined}
                  whileTap={canAccept ? { scale: 0.96 } : undefined}
                  aria-busy={accepting || undefined}
                  // Off in its own colours: fading the button takes its label under 4.5 to 1.
                  className={`flex items-center gap-2 ${accepting ? "cursor-progress" : "aria-disabled:cursor-not-allowed"} aria-disabled:bg-surface aria-disabled:text-text-muted aria-disabled:shadow-none aria-disabled:hover:bg-surface ${primary}`}
                >
                  {accepting && <Spinner />}
                  Accept
                </motion.button>
              </div>
            </div>
          </motion.div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
