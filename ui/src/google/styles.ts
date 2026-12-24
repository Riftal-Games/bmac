/** Motion and class names the Google cards and dialogs share. */
export const ease = [0.22, 1, 0.36, 1] as const;

export const enter = {
  initial: { opacity: 0, y: 6 },
  animate: { opacity: 1, y: 0 },
  transition: { duration: 0.24, ease },
};

export const focusRing = "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent";
export const pill =
  "min-h-(--control-height) rounded-full px-4 py-1.5 text-sm font-semibold transition-colors duration-(--duration-fast) ease-(--ease-out)";
export const quiet = `${pill} border border-border bg-surface text-text-muted hover:border-accent/50 hover:text-text ${focusRing}`;
export const primary = `${pill} bg-accent text-accent-ink shadow-[var(--glow-accent)] hover:bg-accent-strong ${focusRing}`;
// Hover darkens the fill: a stronger one takes the label under 4.5 to 1.
export const danger = `${pill} border border-danger/40 bg-danger/10 text-danger hover:border-danger/70 hover:bg-danger/5 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-danger`;
