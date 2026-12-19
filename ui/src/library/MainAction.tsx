import { motion } from "motion/react";
import { Tooltip } from "radix-ui";
import { useId, useState, type ReactNode, type Ref } from "react";
import { Spinner } from "../google/Spinner";
import { DownloadIcon, PlayIcon } from "./icons";
import { ease, focusRing } from "./motion";
import { PLAY_OFF, type MainAction } from "./headerAction";

const shape = `flex h-14 min-w-40 shrink-0 items-center justify-center gap-2.5 rounded-md px-7 text-base font-semibold whitespace-nowrap transition-[background-color,color,box-shadow,translate,scale] duration-(--duration-fast) ease-(--ease-out) ${focusRing}`;
const on = "bg-accent text-accent-ink shadow-[var(--glow-accent)] hover:-translate-y-px hover:bg-accent-strong active:translate-y-0 active:scale-[0.98]";
// Off looks like the same button greyed, so Play reads as Play before it works.
const off = "cursor-not-allowed bg-surface text-text-muted shadow-none";
const waiting = "cursor-progress bg-surface text-text-muted shadow-none";

/**
 * The profile header's main action. One button element serves every kind, so focus stays on it when signing in or a
 * download moves it from one kind to the next. A disabled kind keeps the button focusable with `aria-disabled`, so its
 * reason can be reached. Play's reason shows in a tooltip on hover, focus and press.
 */
export function MainActionButton({
  action,
  describedBy,
  onSignIn,
  onDownload,
  onPlayOff,
  buttonRef,
}: {
  action: MainAction;
  describedBy: string | undefined;
  onSignIn: () => void;
  onDownload: () => void;
  onPlayOff: () => void;
  buttonRef?: Ref<HTMLButtonElement>;
}) {
  const [tip, setTip] = useState(false);
  const playReason = useId();

  if (action.kind === "checking") {
    return <span aria-hidden data-testid="main-action-loading" className="h-14 w-40 shrink-0 animate-pulse rounded-md bg-surface" />;
  }

  let content: ReactNode;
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
      content = (
        <>
          {action.waiting && <Spinner />}
          Sign in to play
        </>
      );
      onClick = () => {
        if (!action.waiting) onSignIn();
      };
      break;
    case "play":
      disabled = true;
      look = off;
      description = playReason;
      content = (
        <>
          <PlayIcon />
          Play
        </>
      );
      onClick = (event) => {
        // Radix closes a tooltip on click; here the click is what shows it.
        event.preventDefault();
        setTip(true);
        onPlayOff();
      };
      break;
    case "download":
      busy = action.busy;
      disabled = action.off;
      look = action.busy ? waiting : action.off ? off : on;
      content = (
        <>
          {action.busy ? <Spinner /> : <DownloadIcon />}
          {action.running ? "Downloading" : "Download"}
        </>
      );
      onClick = () => {
        if (!action.off) onDownload();
      };
      break;
  }

  return (
    <Tooltip.Provider delayDuration={300}>
      <Tooltip.Root open={action.kind === "play" && tip} onOpenChange={setTip}>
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
            {content}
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
              {PLAY_OFF}
            </motion.div>
          </Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
      {action.kind === "play" && (
        <span id={playReason} className="sr-only">
          {PLAY_OFF}
        </span>
      )}
    </Tooltip.Provider>
  );
}
