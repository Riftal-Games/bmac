import { motion } from "motion/react";
import { useId, useLayoutEffect, useRef, type RefObject } from "react";
import { Spinner } from "../google/Spinner";
import type { GameCheck } from "../game/gameView";
import type { InstalledErrorKind } from "../ipc/versions";
import { ConfirmDelete } from "./ConfirmDelete";
import { LoadFailed, Tile } from "./contentParts";
import { CheckIcon, TrashIcon } from "./icons";
import { ease } from "./motion";
import { PacksOutline } from "./PackList";
import { DELETE, deleteQuestion, STOP_GAME_FIRST, VERSIONS_FAILED } from "./profileText";
import { Note, quiet } from "./Sheet";
import type { VersionDeletion } from "./useDeleteVersion";
import type { Loaded } from "./useLoad";
import {
  DELETING,
  deleteVersionFailure,
  deleteVersionLabel,
  deletingVersionLabel,
  GAME_VERSIONS,
} from "./versionText";

const deleteButton = `${quiet} gap-2 aria-busy:cursor-progress aria-disabled:cursor-not-allowed aria-disabled:active:scale-100 aria-disabled:hover:border-border aria-disabled:hover:bg-transparent [&[aria-disabled]:not([aria-busy])]:opacity-60`;

/** What Settings needs to list the installed versions and delete one. */
export type VersionsControl = {
  installed: Loaded<string[], InstalledErrorKind>;
  onRetry: () => void;
  deletion: VersionDeletion;
  /** Why every Delete is off, or null when they are on. */
  off: string | null;
  /** The game check as it is when a delete is answered. */
  check: RefObject<GameCheck>;
};

/**
 * Settings' list of the game versions on this Mac, newest first, each with Delete. With none installed there is no
 * section. `headingRef` takes focus when no row can.
 */
export function SettingsVersions({
  installed,
  onRetry,
  deletion,
  off,
  check,
  headingRef,
}: VersionsControl & { headingRef: RefObject<HTMLHeadingElement | null> }) {
  const titleId = useId();
  const reasonId = useId();
  const buttons = useRef(new Map<string, HTMLButtonElement>());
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
    (next ?? headingRef.current)?.focus();
  });

  const onClosed = () => {
    const row = lastAsked.current === null ? undefined : buttons.current.get(lastAsked.current);
    if (row) row.focus();
    else if (document.activeElement === null || document.activeElement === document.body) headingRef.current?.focus();
  };

  // The reason under the heading already says it for a refused delete.
  const failureLine =
    failure === null || (failure.kind === "playing" && off === STOP_GAME_FIRST)
      ? null
      : deleteVersionFailure(failure.kind, failure.name);

  return (
    <>
      {(installed.status !== "ready" || names.length > 0) && (
        <section aria-labelledby={titleId} className="flex flex-col gap-2">
          <h2 id={titleId} className="text-base font-semibold tracking-tight">
            {GAME_VERSIONS}
          </h2>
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
          {names.length > 0 && off !== null && (
            <Note id={reasonId} tone="muted">
              {off}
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
                    className="group flex h-16 items-center gap-3 border-b border-border/60 px-3 transition-colors duration-(--duration-fast) ease-(--ease-out) hover:bg-surface/40"
                  >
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
                        if (!working && !unavailable) deletion.ask(name);
                      }}
                      className={deleteButton}
                    >
                      {working ? <Spinner /> : <TrashIcon />}
                      {working ? DELETING : DELETE}
                    </button>
                  </motion.li>
                );
              })}
            </ul>
          )}
        </section>
      )}
      {failureLine !== null && (
        <div role="alert">
          <Note tone="danger">{failureLine}</Note>
        </div>
      )}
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
