import { motion } from "motion/react";
import { useEffect, useId, useRef, type ReactNode, type Ref } from "react";
import type { GameLog } from "../game/gameLog";
import { Spinner } from "../google/Spinner";
import type { Profile } from "../ipc/profiles";
import { DownloadCard } from "../versions/Download";
import type { DownloadState } from "../versions/useDownload";
import { GameLogDetails } from "./GameLogDetails";
import { MainActionButton } from "./MainAction";
import { SIGN_IN_LINE, type MainAction, type Reason } from "./headerAction";
import { ease, focusRing } from "./motion";
import { ProfileOptions } from "./ProfileOptions";
import { CHOOSE_VERSION, VERSIONS_FAILED } from "./profileText";
import type { ProfilesView } from "./ProfileList";
import { ContentTabs, ContentTabsOutline } from "./ContentTabs";
import type { DeleteControl } from "./useDeleteContent";
import type { ImportControl } from "./useImport";
import type { VersionChoices } from "./versionChoices";
import { VersionPicker } from "./VersionPicker";

function Backdrop({ dim }: { dim: boolean }) {
  return (
    <div
      aria-hidden
      className={`pointer-events-none absolute -top-40 left-1/4 h-80 w-[40rem] rounded-full blur-3xl transition-colors duration-(--duration-slow) ease-(--ease-out) ${
        dim ? "bg-surface/40" : "bg-tile/35"
      }`}
    />
  );
}

// The header wraps in a window too narrow for one row. Under 1104 px the hint takes its own line, and under 924 px the
// name takes a row of its own, with the picker and main action below it. From 924 px up those two fit beside the name at
// the main action's widest label, even with a scrollbar, so neither a label nor a scrollbar moves them between rows.
// The queries are on the window's width, which a scrollbar leaves alone. The name's block keeps one height, so the name
// stays put when a download takes the picker and main action away.
const headerRow =
  "flex h-14 min-w-0 items-center gap-4 max-[1104px]:h-auto max-[1104px]:min-h-14 max-[1104px]:flex-wrap max-[1104px]:gap-y-2";
const nameBlock =
  "flex min-w-0 items-center gap-2 max-[1104px]:min-h-14 max-[1104px]:flex-1 max-[1104px]:basis-40 max-[924px]:basis-full";
const spacer = "flex-1 max-[1104px]:hidden";
const controlsBlock = "flex shrink-0 items-center gap-4 max-[1104px]:ml-auto";

/** The header's outline with nothing in it: pulsing while the profiles load, still when there is no profile. */
function Outline({ pulse }: { pulse: boolean }) {
  const shade = pulse ? "animate-pulse bg-surface" : "bg-surface/50";
  return (
    <div aria-hidden className={headerRow}>
      <span className={nameBlock}>
        <span className={`h-8 w-56 max-w-full rounded-full ${shade}`} />
      </span>
      <span className={spacer} />
      {/* As wide as the picker and main action when narrow, so it wraps as they do. */}
      <span className={`${controlsBlock} max-[1104px]:w-93 max-[1104px]:justify-end`}>
        <span className={`h-14 w-45 rounded-md ${shade}`} />
      </span>
    </div>
  );
}

/** What the header needs to offer and save a version. */
export type VersionControl = {
  choices: VersionChoices;
  loading: boolean;
  listFailed: boolean;
  onRetryList: () => void;
  onChoose: (version: string) => void;
  saving: boolean;
  failure: string | null;
};

/** What the header's options menu needs, and the line saying why duplicating or deleting this profile failed. */
export type OptionsControl = {
  /** Why Duplicate is off, or null when it is on. */
  duplicateOff: string | null;
  duplicating: boolean;
  /** Why Delete is off, or null when it is on. */
  deleteOff: string | null;
  onRename: () => void;
  onWindowSize: () => void;
  onDuplicate: () => Promise<void> | null;
  onDelete: () => void;
  failure: string | null;
  triggerRef?: Ref<HTMLButtonElement>;
};

/** What the header's main action needs: what it is, and the steps it and its reason take. */
export type ActionControl = {
  action: MainAction;
  /** This profile's version's download, while it runs. */
  running: Extract<DownloadState, { status: "running" }> | null;
  onSignIn: () => void;
  onDownload: () => void;
  onCancel: () => void;
  onReview: () => void;
  onRetrySetup: () => void;
  onPlay: () => void;
  onPlayOff: (reason: string) => void;
  onStop: () => void;
  /** How this profile's last game ended, or why starting or stopping it failed. */
  gameLine: string | null;
  /** Whether {@link gameLine} says the game crashed, which puts Details on it. */
  gameCrashed: boolean;
  /** The log of this profile's game while it runs and after it ends, until the next Play; else null. */
  log: GameLog | null;
  /** Changes each time this profile's launch is refused. */
  refusal: number | null;
};

const lineTones = {
  muted: { text: "text-text-muted", dot: "bg-text-faint" },
  warning: { text: "text-warning", dot: "bg-warning" },
  danger: { text: "text-danger", dot: "bg-danger shadow-[var(--glow-danger)]" },
};

const lineButton = `flex h-(--control-height) shrink-0 items-center rounded-md border border-border px-4 text-sm font-medium text-text transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface ${focusRing}`;

/** A line's dot and sentence, in its tone. */
function LineText({ tone, id, children }: { tone: Reason["tone"]; id?: string; children: string }) {
  const colours = lineTones[tone];
  return (
    <span className={`flex items-center gap-2 text-sm ${colours.text}`}>
      <span aria-hidden className={`size-1.5 shrink-0 rounded-full ${colours.dot}`} />
      <span id={id}>{children}</span>
    </span>
  );
}

function Line({
  children,
  action,
  tone = "danger",
  alert = true,
  id,
}: {
  children: string;
  action?: ReactNode;
  tone?: Reason["tone"];
  alert?: boolean;
  id?: string;
}) {
  return (
    <motion.div
      initial={{ opacity: 0, y: -4 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.22, ease }}
      role={alert ? "alert" : undefined}
      className="flex min-h-(--control-height) items-center justify-end gap-3"
    >
      <LineText tone={tone} id={id}>
        {children}
      </LineText>
      {action}
    </motion.div>
  );
}

/** A reason under its screen's controls, with the step that unblocks it, if there is one. */
export function ReasonLine({
  reason,
  id,
  control,
  reviewRef,
  retryRef,
  retrying = false,
}: {
  reason: Reason;
  id?: string;
  control: Pick<ActionControl, "onReview" | "onRetrySetup">;
  reviewRef?: Ref<HTMLButtonElement>;
  retryRef?: Ref<HTMLButtonElement>;
  /** Retry is running: it stays in the keyboard's reach, spins and takes no press. */
  retrying?: boolean;
}) {
  const step =
    reason.action === "review" ? (
      <motion.button
        ref={reviewRef}
        type="button"
        onClick={control.onReview}
        whileTap={{ scale: 0.97 }}
        className={lineButton}
      >
        Review terms
      </motion.button>
    ) : reason.action === "retry" ? (
      <motion.button
        ref={retryRef}
        type="button"
        aria-busy={retrying || undefined}
        aria-disabled={retrying || undefined}
        onClick={retrying ? undefined : control.onRetrySetup}
        whileTap={retrying ? undefined : { scale: 0.97 }}
        className={retrying ? `${lineButton} relative cursor-progress` : lineButton}
      >
        {/* Unseen rather than gone, so the button keeps its name and size, and the line its height. */}
        {retrying ? <span className="opacity-0">Retry</span> : "Retry"}
        {retrying && (
          <span aria-hidden className="absolute inset-0 flex items-center justify-center">
            <Spinner />
          </span>
        )}
      </motion.button>
    ) : undefined;
  return (
    <Line key={reason.text} tone={reason.tone} alert={reason.alert} id={id} action={step}>
      {reason.text}
    </Line>
  );
}

const SIGN_IN_REASON: Reason = {
  text: SIGN_IN_LINE,
  tone: "muted",
  beside: true,
  action: null,
  alert: false,
};

function Header({
  profile,
  version,
  control,
  options,
  reviewRef,
}: {
  profile: Profile;
  version: VersionControl;
  control: ActionControl;
  options: OptionsControl;
  reviewRef?: Ref<HTMLButtonElement>;
}) {
  const trigger = useRef<HTMLButtonElement>(null);
  const mainButton = useRef<HTMLButtonElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const reasonId = useId();
  const { action, running } = control;
  const reason =
    action.kind === "sign_in" ? SIGN_IN_REASON : action.kind === "download" ? action.reason : null;

  // The card takes the main action's place and gives it back, and unpacking takes Cancel away. Focus on whatever went
  // moves to what stands in its place; focus anywhere else stays where it is.
  const focusKey = running === null ? "action" : running.phase === "extracting" ? "card" : "cancel";
  const lastFocusKey = useRef(focusKey);
  useEffect(() => {
    if (lastFocusKey.current === focusKey) return;
    lastFocusKey.current = focusKey;
    const active = document.activeElement;
    if (active !== null && active !== document.body) return;
    const target =
      focusKey === "action"
        ? mainButton.current
        : focusKey === "cancel"
          ? cancel.current
          : card.current?.querySelector<HTMLElement>("[data-testid=download-card]");
    target?.focus();
  }, [focusKey]);
  return (
    <motion.div
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.26, ease }}
      className="flex flex-col gap-2"
    >
      <header className={headerRow}>
        <div className={nameBlock}>
          <h1 title={profile.name} className="min-w-0 truncate text-title font-bold tracking-tight">
            {profile.name}
          </h1>
          <ProfileOptions
            duplicateOff={options.duplicateOff}
            duplicating={options.duplicating}
            onDuplicate={options.onDuplicate}
            deleteOff={options.deleteOff}
            onRename={options.onRename}
            onWindowSize={options.onWindowSize}
            onDelete={options.onDelete}
            triggerRef={options.triggerRef}
          />
        </div>
        <span className={spacer} />
        {!running && reason?.beside && (
          <motion.span
            key={reason.text}
            id={reasonId}
            initial={{ opacity: 0, x: 4 }}
            animate={{ opacity: 1, x: 0 }}
            transition={{ duration: 0.2, ease }}
            // The empty picker already shows these words, so here they only describe the greyed action.
            className={
              reason.text === CHOOSE_VERSION
                ? "sr-only"
                : "max-w-44 shrink-0 text-right text-[13px] leading-snug text-text-muted max-[1104px]:order-last max-[1104px]:w-full max-[1104px]:max-w-none"
            }
          >
            {reason.text}
          </motion.span>
        )}
        {/* A2: while this profile's version downloads, the card below stands in for the picker and main action. */}
        {!running && (
          <div className={controlsBlock}>
            <div data-testid="profile-version" className="flex shrink-0">
              <VersionPicker
                value={profile.version}
                installed={version.choices.installed}
                available={version.choices.available}
                loading={version.loading}
                onChange={version.onChoose}
                saving={version.saving}
                triggerRef={trigger}
              />
            </div>
            <MainActionButton
              action={action}
              describedBy={reason ? reasonId : undefined}
              onSignIn={control.onSignIn}
              onDownload={control.onDownload}
              onPlay={control.onPlay}
              onPlayOff={control.onPlayOff}
              onStop={control.onStop}
              refusal={control.refusal}
              buttonRef={mainButton}
            />
          </div>
        )}
      </header>
      {!running && reason && !reason.beside && (
        <ReasonLine
          reason={reason}
          id={reasonId}
          control={{
            ...control,
            // The line goes while the setup runs again, so focus moves to the action it serves.
            onRetrySetup: () => {
              mainButton.current?.focus();
              control.onRetrySetup();
            },
          }}
          reviewRef={reviewRef}
        />
      )}
      {running && (
        <div ref={card}>
          <DownloadCard state={running} onCancel={control.onCancel} cancelRef={cancel} />
        </div>
      )}
      {control.gameLine && !(control.gameCrashed && control.log) && (
        <Line key={control.gameLine}>{control.gameLine}</Line>
      )}
      {control.log && (
        <GameLogDetails
          log={control.log}
          lead={
            control.gameCrashed &&
            control.gameLine && (
              <motion.span
                key={control.gameLine}
                role="alert"
                initial={{ opacity: 0, y: -4 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.22, ease }}
              >
                <LineText tone="danger">{control.gameLine}</LineText>
              </motion.span>
            )
          }
        />
      )}
      {options.failure && <Line key={options.failure}>{options.failure}</Line>}
      {version.failure && <Line>{version.failure}</Line>}
      {version.listFailed && (
        <Line
          action={
            <motion.button
              type="button"
              onClick={() => {
                // The line goes once the list reloads, so focus moves to the picker it serves.
                trigger.current?.focus();
                version.onRetryList();
              }}
              whileTap={{ scale: 0.97 }}
              className={lineButton}
            >
              Retry
            </motion.button>
          }
        >
          {VERSIONS_FAILED}
        </Line>
      )}
    </motion.div>
  );
}

/**
 * The selected profile's header: its name with its options menu, a picker that sets its game version, and the main
 * action. Its content tabs sit under it.
 */
export function ProfilePane({
  view,
  profile,
  version,
  control,
  options,
  playing,
  imports,
  deletions,
  reviewRef,
}: {
  view: ProfilesView;
  profile: Profile | null;
  version: VersionControl;
  control: ActionControl;
  options: OptionsControl;
  /** Whether the shown profile's game runs; its worlds load again when it ends. */
  playing: boolean;
  imports: ImportControl;
  deletions: DeleteControl;
  reviewRef?: Ref<HTMLButtonElement>;
}) {
  const ready = view.status === "ready" && profile !== null;
  return (
    <div data-testid="profile-pane" className="relative flex flex-1 flex-col gap-5 overflow-x-clip p-8">
      <Backdrop dim={!ready} />
      <div className="relative flex flex-col">
        {view.status === "loading" && (
          <div role="status" aria-label="Loading profile">
            <Outline pulse />
          </div>
        )}
        {view.status === "error" && <Outline pulse={false} />}
        {view.status === "ready" &&
          (profile ? (
            <Header
              key={profile.id}
              profile={profile}
              version={version}
              control={control}
              options={options}
              reviewRef={reviewRef}
            />
          ) : (
            <Outline pulse={false} />
          ))}
      </div>
      <div className="relative flex flex-1 flex-col">
        {ready ? (
          <ContentTabs profileId={profile.id} playing={playing} imports={imports} deletions={deletions} />
        ) : (
          <ContentTabsOutline pulse={view.status === "loading"} />
        )}
      </div>
    </div>
  );
}
