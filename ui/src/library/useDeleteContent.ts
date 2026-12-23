import { useLayoutEffect, useRef, useState } from "react";
import { contentDelete, type ContentErrorKind, type ContentItemKind } from "../ipc/content";
import { STOP_GAME_TO_DELETE } from "./deleteText";
import { without } from "./useImport";

/** One world or pack of one profile, as its row named it. Ids are unique only within a profile and kind. */
export type DeleteTarget = { profileId: string; kind: ContentItemKind; id: string; name: string };

/** `shown` counts the lines shown, so the same failure twice is announced twice. */
type Failure = { target: DeleteTarget; kind: ContentErrorKind; shown: number };

/**
 * The content tabs' delete: the confirmation, the call and the line for a call that failed. `profileId` is the shown
 * profile and `gameId` the one whose game starts, runs or stops. The owner must outlive the tabs, to keep a failure.
 *
 * The confirmation is for the item `ask` was given, whatever the lists do after. It closes unused when another
 * profile is shown, or a list no longer holds its item or fails to load. A failure stays with its profile until that
 * profile's next confirmed delete, until a list no longer holds its item, or its game's end for a `playing` one.
 */
export function useDeleteContent(profileId: string | null, gameId: string | null) {
  const [pending, setPending] = useState<DeleteTarget | null>(null);
  const [sent, setSent] = useState<DeleteTarget | null>(null);
  // Every call not yet answered. A profile change closes a confirmation while its call still runs.
  const [unanswered, setUnanswered] = useState<readonly DeleteTarget[]>([]);
  const [failures, setFailures] = useState<ReadonlyMap<string, Failure>>(() => new Map());
  // Changes when the shown profile's lists need loading again.
  const [revision, setRevision] = useState(0);
  const [wasGameId, setWasGameId] = useState(gameId);
  // The last target confirmed, so one confirmation makes one call however often Delete is pressed.
  const confirmed = useRef<DeleteTarget | null>(null);
  const shown = useRef(0);
  const selected = useRef(profileId);
  useLayoutEffect(() => {
    selected.current = profileId;
  }, [profileId]);

  if (pending !== null && pending.profileId !== profileId) setPending(null);

  if (wasGameId !== gameId) {
    setWasGameId(gameId);
    if (wasGameId !== null && failures.get(wasGameId)?.kind === "playing") {
      setFailures((current) => without(current, wasGameId));
    }
  }

  const fail = (target: DeleteTarget, kind: ContentErrorKind) => {
    shown.current += 1;
    const failure = { target, kind, shown: shown.current };
    setFailures((current) => new Map(current).set(target.profileId, failure));
  };

  // A call's answer closes its own confirmation, never one opened since.
  const close = (target: DeleteTarget) => setPending((current) => (current === target ? null : current));

  /** Deletes what the open confirmation names. `onGone` runs if it is then gone and its profile still shown. */
  const confirm = (onGone: (target: DeleteTarget) => void) => {
    const target = pending;
    if (target === null || confirmed.current === target) return;
    confirmed.current = target;
    setFailures((current) => without(current, target.profileId));
    if (target.profileId === gameId) {
      fail(target, "playing");
      close(target);
      return;
    }
    setSent(target);
    setUnanswered((current) => [...current, target]);
    const settle = (gone: boolean) => {
      close(target);
      setUnanswered((current) => current.filter((each) => each !== target));
      if (selected.current !== target.profileId) return;
      if (gone) onGone(target);
      setRevision((current) => current + 1);
    };
    contentDelete(target.profileId, target.kind, target.id).then(
      () => settle(true),
      (kind: ContentErrorKind) => {
        if (kind !== "unknown_item") fail(target, kind);
        settle(kind === "unknown_item");
      },
    );
  };

  const failure = profileId === null ? null : (failures.get(profileId) ?? null);

  /**
   * Drops what names an item the lists no longer hold. `holds` is null for a target no list on screen answers for,
   * and `unreadable` is true when its list failed to load, which also leaves a confirmation nothing to stand on.
   */
  const listed = (holds: (target: DeleteTarget) => boolean | null, unreadable: (target: DeleteTarget) => boolean) => {
    if (pending !== null && sent !== pending && (holds(pending) === false || unreadable(pending))) setPending(null);
    if (failure !== null && holds(failure.target) === false) {
      setFailures((current) => without(current, failure.target.profileId));
    }
  };

  return {
    pending,
    deleting: pending !== null && sent === pending,
    /** Whether a call for the shown profile is still unanswered. */
    running: unanswered.some((target) => target.profileId === profileId),
    /** As `running`, for any profile. */
    runningFor: (id: string) => unanswered.some((target) => target.profileId === id),
    failure,
    revision,
    /** Why Delete is off in the shown profile's menus, or null when it is on. */
    off: profileId !== null && profileId === gameId ? STOP_GAME_TO_DELETE : null,
    ask: setPending,
    cancel: () => setPending(null),
    confirm,
    listed,
  };
}

export type DeleteControl = ReturnType<typeof useDeleteContent>;
