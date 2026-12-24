import { motion } from "motion/react";
import { useEffect, useId, useLayoutEffect, useRef, useState, type Ref, type RefObject } from "react";
import { Spinner } from "../google/Spinner";
import type { GameCheck } from "../game/gameView";
import type { InstalledErrorKind } from "../ipc/versions";
import type { Block } from "../versions/downloadBlock";
import { ConfirmDelete } from "./ConfirmDelete";
import { LoadFailed, Tile } from "./contentParts";
import { ImportMenuButton } from "./ImportButton";
import { IMPORT } from "./importText";
import { CheckIcon, FileIcon, FolderIcon, TrashIcon } from "./icons";
import { MenuItem } from "./menu";
import { ReasonLine } from "./ProfilePane";
import { ease } from "./motion";
import { PacksOutline } from "./PackList";
import { DELETE, deleteQuestion, STOP_GAME_FIRST, VERSIONS_FAILED } from "./profileText";
import { Note, quiet } from "./Sheet";
import type { VersionDeletion } from "./useDeleteVersion";
import type { ImportSource, VersionImport } from "./useImportVersion";
import type { Loaded } from "./useLoad";
import { modalOpen, useModalOpen } from "./useModalOpen";
import {
  APK_FILES,
  DELETING,
  deleteVersionFailure,
  deleteVersionLabel,
  deletingVersionLabel,
  GAME_VERSIONS,
  IMPORTING,
  VERSION_FOLDER,
} from "./versionText";

const deleteButton = `${quiet} gap-2 aria-busy:cursor-progress aria-disabled:cursor-not-allowed aria-disabled:active:scale-100 aria-disabled:hover:border-border aria-disabled:hover:bg-transparent [&[aria-disabled]:not([aria-busy])]:opacity-60`;

/** What Settings needs to list the installed versions, import one and delete one. */
export type VersionsControl = {
  installed: Loaded<string[], InstalledErrorKind>;
  onRetry: () => void;
  deletion: VersionDeletion;
  /** Why every Delete is off, or null when they are on. */
  off: string | null;
  /** The game check as it is when a delete is answered. */
  check: RefObject<GameCheck>;
  importing: VersionImport;
  /** Why Import is off while it is not itself running, or null. */
  importOff: string | null;
  /** Why importing APK files alone is off, or null: it needs what a download needs. */
  apksOff: string | null;
  /** What keeps Google Play shut, for the line under Import while it matters here, or null for no line. */
  play: Block | null;
  /** Whether the line's Retry is running. The line then stays as it was until Google Play answers. */
  retrying: boolean;
  /** Whether the player pressed Retry and may not have seen how it ended. */
  retryPressed: boolean;
  /** Runs as the line shows how a Retry ended, or null once that has been reported. */
  onRetryShown: (() => void) | null;
  onReview: () => void;
  onRetrySetup: () => void;
  reviewRef?: Ref<HTMLButtonElement>;
};

/**
 * Settings' list of the game versions on this Mac, newest first, each with Delete, under Import. With none installed
 * there is no list. `headingRef` takes focus when no row can.
 */
export function SettingsVersions({
  installed,
  onRetry,
  deletion,
  off,
  check,
  importing,
  importOff,
  apksOff,
  play,
  retrying,
  retryPressed,
  onRetryShown,
  onReview,
  onRetrySetup,
  reviewRef,
  headingRef,
}: VersionsControl & { headingRef: RefObject<HTMLHeadingElement | null> }) {
  const titleId = useId();
  const reasonId = useId();
  const importReasonId = useId();
  const importButton = useRef<HTMLButtonElement>(null);
  const retryButton = useRef<HTMLButtonElement>(null);
  const buttons = useRef(new Map<string, HTMLButtonElement>());
  const importLine = useRef<HTMLDivElement>(null);
  const playLine = useRef<HTMLDivElement>(null);
  const deleteLine = useRef<HTMLDivElement>(null);
  // Whether the player, since Settings was opened, looked in the Import menu and left without choosing.
  const [wentToImport, setWentToImport] = useState(false);
  const underModal = useModalOpen();
  const { asked, running, failure } = deletion;
  const names = installed.status === "ready" ? installed.value : [];
  // The version the last confirmation named, to put focus back on as it closes.
  const lastAsked = useRef(asked);
  useLayoutEffect(() => {
    if (asked !== null) lastAsked.current = asked;
  }, [asked]);

  // A deleted row takes its focus with it: the row that was below gets it, else the heading. Focus the player has
  // since put elsewhere stays.
  const before = useRef({ running, names });
  useLayoutEffect(() => {
    const was = before.current;
    before.current = { running, names };
    if (was.running === null || running !== null || names.includes(was.running)) return;
    if (document.activeElement !== null && document.activeElement !== document.body) return;
    const index = was.names.indexOf(was.running);
    const below = index < 0 ? undefined : was.names[index + 1];
    const next = below === undefined ? undefined : buttons.current.get(below);
    // A row beside the deleted one that is not in view means the player has scrolled away, where the view stays.
    const beside = next ?? buttons.current.get(was.names[index - 1] ?? "");
    const box = beside?.closest("main")?.getBoundingClientRect();
    const row = beside?.getBoundingClientRect();
    const away = box !== undefined && row !== undefined && (row.top < box.top - 1 || row.bottom > box.bottom + 1);
    (next ?? headingRef.current)?.focus({ preventScroll: away });
  });

  // An import can end with focus on nothing, as after the panel; focus the player has since put elsewhere stays.
  const wasImporting = useRef(importing.running);
  useLayoutEffect(() => {
    const ended = wasImporting.current && !importing.running;
    wasImporting.current = importing.running;
    if (ended && (document.activeElement === null || document.activeElement === document.body)) {
      // The player may have scrolled down the list while the import ran.
      importButton.current?.focus({ preventScroll: true });
    }
  });

  const lastFocused = useRef<EventTarget | null>(null);
  useEffect(() => {
    const note = (event: FocusEvent) => {
      lastFocused.current = event.target;
    };
    document.addEventListener("focusin", note);
    return () => document.removeEventListener("focusin", note);
  }, []);

  const lastRetry = useRef<HTMLButtonElement>(null);
  // An answer to Retry can take the line, or draw another, and its focus with it. Focus lost with anything else, as
  // with the account's avatar on signing out, is for that to place.
  const wasRetrying = useRef(retrying);
  useLayoutEffect(() => {
    const ended = wasRetrying.current && !retrying;
    wasRetrying.current = retrying;
    const lost = document.activeElement === null || document.activeElement === document.body;
    if (ended && lost && lastFocused.current === lastRetry.current) {
      (retryButton.current ?? importButton.current)?.focus({ preventScroll: true });
    }
  });
  // Declared after the effect above, which needs the button from before this draw.
  useLayoutEffect(() => {
    if (retryButton.current) lastRetry.current = retryButton.current;
  });

  const startImport = (source: ImportSource) => {
    // A delete's line would stand beside the import's, or outlast what it says.
    deletion.clearOutcome();
    importing.start(source);
  };

  const onClosed = () => {
    const row = lastAsked.current === null ? undefined : buttons.current.get(lastAsked.current);
    // A delete that was sent can have its line in view, which the row must not scroll away.
    if (row) row.focus({ preventScroll: deletion.running !== null || deletion.failure !== null });
    else if (document.activeElement === null || document.activeElement === document.body) headingRef.current?.focus();
  };

  // The reason under the heading already says it for a refused delete.
  const failureLine =
    failure === null || (failure.kind === "playing" && off === STOP_GAME_FIRST)
      ? null
      : deleteVersionFailure(failure.kind, failure.name);

  // A delete's line stands under its row, and under the list when that has no such row.
  const failedRow = failureLine !== null && failure !== null && names.includes(failure.name) ? failure.name : null;
  const deleteLineShown = failureLine !== null && (
    <div ref={deleteLine} role="alert" className="flex justify-end px-3 pb-3 text-right wrap-anywhere">
      <Note tone="danger">{failureLine}</Note>
    </div>
  );

  // The line under the heading says why every Delete is off, and serves Import too when the reason is the same.
  const note = names.length > 0 ? off : null;
  const importOffBeside = importOff !== null && importOff !== note ? importOff : null;

  const showPlay =
    play !== null &&
    // With no version installed, this line is where a new player finds the way in.
    (wentToImport ||
      importing.blocked ||
      retrying ||
      retryPressed ||
      (installed.status !== "loading" && names.length === 0));

  // Each failure is brought into view once, as it arrives or when the player is back to see it. A passive effect, so
  // that it runs after the pane has kept the focused element where it was.
  useEffect(() => {
    // What a sheet covers has not been seen. `underModal` draws this again as the sheet goes.
    if (underModal || modalOpen()) return;
    if (!retrying && playLine.current) onRetryShown?.();
    const show = (element: Element | null) => element?.scrollIntoView?.({ block: "nearest" });
    const imported = importLine.current ?? (importing.blocked ? playLine.current : null);
    if (imported && importing.takeNews()) {
      // The line stands under Import, which may hold focus and stays in view with it.
      show(importButton.current);
      show(imported);
    }
    const refused = deletion.failure?.kind === "playing" ? document.getElementById(reasonId) : null;
    const deleted = deleteLine.current ?? refused;
    if (deleted && deletion.takeNews()) show(deleted);
  });

  return (
    <>
      <section aria-labelledby={titleId} className="flex flex-col gap-2">
        <div className="flex min-h-(--control-height) items-center gap-3">
          <h2 id={titleId} className="shrink-0 text-base font-semibold tracking-tight">
            {GAME_VERSIONS}
          </h2>
          <span className="flex min-w-0 flex-1 justify-end text-right">
            {importOffBeside !== null && (
              <Note id={importReasonId} tone="muted">
                {importOffBeside}
              </Note>
            )}
          </span>
          <ImportMenuButton
            label={importing.running ? IMPORTING : IMPORT}
            busy={importing.running}
            off={importing.running || importOff !== null}
            describedBy={importOff === null ? undefined : importOffBeside === null ? reasonId : importReasonId}
            buttonRef={importButton}
            onClose={() => setWentToImport(true)}
          >
            <MenuItem icon={<FolderIcon />} label={VERSION_FOLDER} onSelect={() => startImport("folder")} />
            <MenuItem
              icon={<FileIcon />}
              label={APK_FILES}
              disabled={apksOff !== null}
              focusableWhenOff
              reason={apksOff ?? undefined}
              onSelect={() => startImport("apks")}
            />
          </ImportMenuButton>
        </div>
        {showPlay && (
          <div ref={playLine}>
            <ReasonLine
              reason={{
                text: play.text,
                tone: play.action === "review" ? "warning" : play.action === "retry" ? "danger" : "muted",
                beside: false,
                action: play.action,
                alert: play.action === "retry",
              }}
              control={{
                onReview,
                onRetrySetup: () => {
                  // WebKit does not focus a button on click, and focus has to stay on this one.
                  retryButton.current?.focus();
                  onRetrySetup();
                },
              }}
              reviewRef={reviewRef}
              retryRef={retryButton}
              retrying={retrying}
            />
          </div>
        )}
        {importing.failure !== null && (
          <div ref={importLine} role="alert" className="flex justify-end wrap-anywhere">
            <Note tone="danger">{importing.failure}</Note>
          </div>
        )}
        {installed.status === "loading" && <PacksOutline label="Loading versions" />}
        {installed.status === "error" && (
          <LoadFailed
            onRetry={() => {
              // Retry goes once the list loads.
              headingRef.current?.focus();
              onRetry();
            }}
          >
            {VERSIONS_FAILED}
          </LoadFailed>
        )}
        {note !== null && (
          <Note id={reasonId} tone="muted">
            {note}
          </Note>
        )}
        {names.length > 0 && (
          <ul className="flex flex-col">
            {names.map((name, index) => {
              const working = running === name;
              const unavailable = !working && (off !== null || running !== null);
              return (
                <motion.li
                  key={name}
                  layout="position"
                  initial={{ opacity: 0, y: 4 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={{ duration: 0.22, ease, delay: Math.min(index, 8) * 0.03 }}
                  className="group flex flex-col border-b border-border/60 transition-colors duration-(--duration-fast) ease-(--ease-out) hover:bg-surface/40"
                >
                  <div className="flex h-16 items-center gap-3 px-3">
                    <Tile shape="size-9 shrink-0 rounded-sm" testId="version-tile" icon={<CheckIcon />} picture={undefined} />
                    <span title={name} className="min-w-0 flex-1 truncate text-sm font-semibold text-text tabular-nums">
                      {name}
                    </span>
                    <button
                      ref={(node) => {
                        if (node) buttons.current.set(name, node);
                        return () => {
                          buttons.current.delete(name);
                        };
                      }}
                      type="button"
                      aria-label={working ? deletingVersionLabel(name) : deleteVersionLabel(name)}
                      aria-busy={working || undefined}
                      aria-disabled={working || unavailable || undefined}
                      aria-describedby={unavailable && off !== null ? reasonId : undefined}
                      onClick={() => {
                        if (working || unavailable) return;
                        // A delete can make the import's line false, as with a version already installed or a full disk.
                        importing.clearOutcome();
                        deletion.ask(name);
                      }}
                      className={deleteButton}
                    >
                      {working ? <Spinner /> : <TrashIcon />}
                      {working ? DELETING : DELETE}
                    </button>
                  </div>
                  {failedRow === name && deleteLineShown}
                </motion.li>
              );
            })}
          </ul>
        )}
      </section>
      {failedRow === null && deleteLineShown}
      <ConfirmDelete
        question={asked === null ? null : deleteQuestion(asked)}
        deleting={false}
        off={off !== null}
        onConfirm={() => {
          if (off === null) deletion.confirm(check);
        }}
        onCancel={deletion.cancel}
        onClosed={onClosed}
      />
    </>
  );
}
