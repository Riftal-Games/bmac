import { motion } from "motion/react";
import { Dialog } from "radix-ui";
import { useEffect, useId, useRef, type ReactNode, type Ref } from "react";
import type { GooglePlayErrorKind } from "../ipc/google";
import { Spinner } from "./Spinner";
import { danger, ease, enter, focusRing, primary, quiet } from "./styles";
import type { useGoogleTerms } from "./useGoogleTerms";

type Terms = ReturnType<typeof useGoogleTerms>;

const playFailures: Record<GooglePlayErrorKind, string> = {
  network: "Check your internet connection, then try again.",
  refused: "Google Play refused the request. Try again later, or sign out and sign in again.",
  store: "bmac couldn't read the account token from the macOS Keychain. If a Keychain prompt appeared, allow it.",
  not_signed_in: "bmac has no usable account token for Google Play. Sign out, then sign in again.",
  not_checked_in: "Google Play isn't set up for this account yet. Try again.",
  terms_changed: "Google changed its terms. Try again to read the new ones.",
  unusable: "Google Play sent an answer bmac can't read. Try again in a moment.",
  unknown: "Something unexpected went wrong. Try again.",
};

function Row({
  tone,
  icon,
  title,
  rowRef,
  children,
}: {
  tone: "accent" | "warning" | "muted";
  icon: ReactNode;
  title: string;
  rowRef?: Ref<HTMLDivElement>;
  children?: ReactNode;
}) {
  const tones = {
    accent: "border-accent/30 bg-accent/5",
    warning: "border-warning/30 bg-warning/5",
    muted: "border-border bg-surface/40",
  };
  const marks = { accent: "bg-accent/15 text-accent", warning: "bg-warning/15 text-warning", muted: "text-text-faint" };
  return (
    <motion.div
      key={title}
      {...enter}
      ref={rowRef}
      tabIndex={-1}
      className={`flex items-center gap-3 rounded-md border px-4 py-3 text-sm outline-none ${tones[tone]}`}
    >
      <span aria-hidden className={`grid size-7 shrink-0 place-items-center rounded-full font-bold ${marks[tone]}`}>
        {icon}
      </span>
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="font-semibold text-text">{title}</span>
        {children}
      </div>
    </motion.div>
  );
}

/** The signed-in account's Google Play state, under the account summary. */
export function PlayStatus({
  terms,
  reviewRef,
  rowRef,
}: {
  terms: Terms;
  reviewRef: Ref<HTMLButtonElement>;
  rowRef: Ref<HTMLDivElement>;
}) {
  const titleId = useId();
  const { state } = terms;
  if (state.status === "idle") return null;
  if (state.status === "check_failed") {
    return (
      <motion.div
        {...enter}
        role="alert"
        aria-labelledby={titleId}
        className="flex items-center gap-3 rounded-md border border-danger/40 bg-danger/10 px-4 py-3 text-sm"
      >
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span id={titleId} className="font-semibold text-danger">
            Couldn't set up Google Play
          </span>
          <span className="text-text-muted">{playFailures[state.kind]}</span>
        </div>
        <motion.button type="button" onClick={terms.retry} whileTap={{ scale: 0.96 }} className={danger}>
          Retry
        </motion.button>
      </motion.div>
    );
  }
  if (state.status === "checking" && !state.changed) {
    return (
      <Row tone="muted" icon={<Spinner />} title="Checking Google Play…" rowRef={rowRef}>
        <span className="text-text-muted">Setting up this account with Google Play.</span>
      </Row>
    );
  }
  if (state.status === "not_required" || state.status === "accepted") {
    return (
      <Row
        tone="accent"
        icon="✓"
        title={state.status === "accepted" ? "Google Play's terms accepted" : "Google Play is ready"}
        rowRef={rowRef}
      >
        <span className="text-text-muted">Downloads are available for this account.</span>
      </Row>
    );
  }
  return (
    <Row tone="warning" icon="!" title="Google Play's terms are waiting" rowRef={rowRef}>
      <span className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <span className="text-text-muted">Downloads stay off until you accept them.</span>
        <motion.button
          ref={reviewRef}
          type="button"
          onClick={terms.review}
          whileHover={{ y: -1 }}
          whileTap={{ scale: 0.96 }}
          className={quiet}
        >
          Review terms
        </motion.button>
      </span>
    </Row>
  );
}

function TermsText({ paragraphs }: { paragraphs: string[][] | null }) {
  if (paragraphs === null) {
    return (
      <div aria-hidden className="flex flex-col gap-2.5">
        <span className="text-xs text-text-faint">Fetching the new terms from Google…</span>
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
      <p className="flex items-start gap-2.5 text-warning">
        <span aria-hidden className="font-bold">
          !
        </span>
        bmac couldn't show Google's terms, so they can't be accepted here.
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
                  Google asks you to accept the Google Play Terms of Service before you can download.
                </Dialog.Description>
              </div>
              <Dialog.Close
                aria-label="Close"
                className={`grid size-7 shrink-0 place-items-center rounded-full text-text-faint transition-colors duration-(--duration-fast) ease-(--ease-out) hover:bg-surface hover:text-text ${focusRing}`}
              >
                <span aria-hidden>✕</span>
              </Dialog.Close>
            </div>

            {changed && (
              <Notice tone="warning" title="Google changed its terms">
                These are the new terms. Read them, then accept again if you agree.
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
              <TermsText paragraphs={paragraphs} />
            </div>

            {required?.failure && (
              <Notice tone="danger" title="Couldn't accept the terms">
                {playFailures[required.failure]}
              </Notice>
            )}

            <div className="flex flex-wrap items-center justify-between gap-3">
              <span className="text-xs text-text-faint">bmac never signs you up for Google's marketing e-mails.</span>
              <div className="flex gap-2">
                <Dialog.Close className={quiet}>Not now</Dialog.Close>
                <motion.button
                  type="button"
                  aria-disabled={!canAccept}
                  onClick={canAccept ? accept : undefined}
                  whileHover={canAccept ? { y: -1 } : undefined}
                  whileTap={canAccept ? { scale: 0.96 } : undefined}
                  className={`flex items-center gap-2 aria-disabled:cursor-not-allowed aria-disabled:opacity-60 ${primary}`}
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
