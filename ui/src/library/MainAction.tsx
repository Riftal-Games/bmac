import { motion } from "motion/react";
import { Tooltip } from "radix-ui";
import { useId, useState, type ReactNode, type Ref } from "react";
import { Spinner } from "../google/Spinner";
import { DownloadIcon, PlayIcon, StopIcon } from "./icons";
import { ease, focusRing } from "./motion";
import type { MainAction } from "./headerAction";
import { STOP, STOPPING } from "./profileText";

const shape = `flex h-14 min-w-40 shrink-0 items-center justify-center rounded-md px-7 text-base font-semibold whitespace-nowrap transition-[background-color,color,box-shadow,translate,scale] duration-(--duration-fast) ease-(--ease-out) ${focusRing}`;
const press = "hover:-translate-y-px active:translate-y-0 active:scale-[0.98]";
const on = `bg-accent text-accent-ink shadow-[var(--glow-accent)] hover:bg-accent-strong ${press}`;
// Stop sits apart from Play's green, and warms to the danger colour only under the pointer. Its fill darkens with it,
// as that colour is under 4.5 to 1 on the resting one.
const stopLook = `bg-surface-strong text-text shadow-[var(--shadow-raised)] ring-1 ring-border ring-inset hover:bg-surface hover:text-danger hover:ring-danger/50 ${press}`;
// Off looks like the same button greyed, so Play reads as Play before it works.
const off = "cursor-not-allowed bg-surface text-text-muted shadow-none";
const waiting = "cursor-progress bg-surface text-text-muted shadow-none";

/**
 * The profile header's main action. One button element serves every kind, so focus stays on it when signing in, a
 * download or a game moves it from one kind to the next. A disabled kind keeps the button focusable with
 * `aria-disabled`, so its reason can be reached. A greyed Play's reason shows in a tooltip on hover, focus and press,
 * and by itself when a launch is refused.
 */
export function MainActionButton({
  action,
  describedBy,
  onSignIn,
  onDownload,
  onPlay,
  onPlayOff,
  onStop,
  refusal = null,
  buttonRef,
}: {
  action: MainAction;
  describedBy: string | undefined;
  onSignIn: () => void;
  onDownload: () => void;
  onPlay: () => void;
  onPlayOff: (reason: string) => void;
  onStop: () => void;
  /** Changes each time this profile's launch is refused, which opens the tooltip by itself. */
  refusal?: number | null;
  buttonRef?: Ref<HTMLButtonElement>;
}) {
  const [tip, setTip] = useState(false);
  const playReason = useId();
  // Seeded with the refusal there is when the button mounts, so one made before it showed opens nothing.
  const [lastRefusal, setLastRefusal] = useState(refusal);
  if (lastRefusal !== refusal) {
    setLastRefusal(refusal);
    // This profile's launch came back refused: say why without waiting for the player to ask.
    if (refusal !== null) setTip(true);
  }
  const offReason = action.kind === "play" && action.state === "off" ? action.reason : null;
  // A tooltip asked for by a greyed Play ends with it, so a later greyed Play doesn't open one unasked.
  if (offReason === null && tip) setTip(false);

  if (action.kind === "checking") {
    return <span aria-hidden data-testid="main-action-loading" className="h-14 w-40 shrink-0 animate-pulse rounded-md bg-surface" />;
  }

  let icon: ReactNode;
  let label: string;
  let look = on;
  let disabled = false;
  let busy = false;
  let onClick: (event: React.MouseEvent) => void = () => {};
  let description = describedBy;

  switch (action.kind) {
    case "sign_in":
      busy = action.waiting;
      disabled = action.waiting;
      look = action.waiting ? waiting : on;
      icon = action.waiting ? <Spinner /> : null;
      label = "Sign in to play";
      onClick = () => {
        if (!action.waiting) onSignIn();
      };
      break;
    case "play":
      label = "Play";
      icon = action.state === "starting" ? <Spinner /> : <PlayIcon />;
      if (action.state === "on") {
        onClick = onPlay;
        break;
      }
      disabled = true;
      busy = action.state === "starting" || action.state === "checking";
      look = action.state === "starting" ? waiting : off;
      description = offReason === null ? undefined : playReason;
      onClick = (event) => {
        if (offReason === null) return;
        // Radix closes a tooltip on click; here the click is what shows it.
        event.preventDefault();
        setTip(true);
        onPlayOff(offReason);
      };
      break;
    case "stop":
      busy = action.stopping;
      disabled = action.stopping;
      look = action.stopping ? waiting : stopLook;
      icon = action.stopping ? <Spinner /> : <StopIcon />;
      label = action.stopping ? STOPPING : STOP;
      onClick = () => {
        if (!action.stopping) onStop();
      };
      break;
    case "download":
      busy = action.busy;
      disabled = action.off;
      look = action.busy ? waiting : action.off ? off : on;
      icon = action.busy ? <Spinner /> : <DownloadIcon />;
      label = action.retry ? "Retry" : "Download";
      onClick = () => {
        if (!action.off) onDownload();
      };
      break;
  }

  return (
    <Tooltip.Provider delayDuration={300}>
      <Tooltip.Root open={offReason !== null && tip} onOpenChange={setTip}>
        <Tooltip.Trigger asChild>
          {/* A plain button: motion's tap gesture sends its own pointerdown on Enter, which would close the tooltip. */}
          <button
            ref={buttonRef}
            type="button"
            data-main-action
            aria-disabled={disabled || undefined}
            aria-busy={busy || undefined}
            aria-describedby={description}
            onClick={onClick}
            className={`${shape} ${look}`}
          >
            <motion.span
              key={label}
              initial={{ opacity: 0, y: 4 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.18, ease }}
              className="flex items-center gap-2.5"
            >
              {icon}
              {label}
            </motion.span>
          </button>
        </Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content side="bottom" align="end" sideOffset={8} className="z-30">
            <motion.div
              initial={{ opacity: 0, y: -4 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.16, ease }}
              className="rounded-md border border-border bg-surface-strong px-3 py-2 text-[13px] text-text shadow-[var(--shadow-popover)]"
            >
              {offReason}
            </motion.div>
          </Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
      {offReason !== null && (
        <span id={playReason} className="sr-only">
          {offReason}
        </span>
      )}
    </Tooltip.Provider>
  );
}
