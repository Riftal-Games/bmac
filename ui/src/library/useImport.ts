import { useLayoutEffect, useRef, useState } from "react";
import {
  contentImport,
  contentImportDropped,
  type Added,
  type ContentErrorKind,
  type ImportResult,
} from "../ipc/content";
import type { ContentTab } from "./ContentTabs";

/** `shown` counts the lines shown, so the same failure twice is announced twice. */
type Failure = { kind: ContentErrorKind; shown: number };
// By profile id.
type Failures = ReadonlyMap<string, Failure>;

export function without<T>(failures: ReadonlyMap<string, T>, id: string): ReadonlyMap<string, T> {
  if (!failures.has(id)) return failures;
  const next = new Map(failures);
  next.delete(id);
  return next;
}

// A behaviour pack wins wherever it comes: an add-on's resource half may be listed first.
function tabFor(added: Added[]): ContentTab | null {
  if (added.some(({ kind }) => kind === "behavior_pack")) return "add-ons";
  const first = added[0];
  if (first === undefined) return null;
  return first.kind === "world" ? "worlds" : "resource-packs";
}

/**
 * The content tabs' chosen tab and their one import, of picked or dropped files. `profileId` is the selected profile
 * and `playingId` the one whose game runs. The owner must outlive the tabs: a second import would wait behind the
 * first with no window to show for it. A failure stays with its profile until that profile's next import, or its
 * game's end for a `playing` one. An answer for a profile that isn't selected changes no tab; that profile's lists
 * load when it is selected.
 */
export function useImport(profileId: string | null, playingId: string | null) {
  const [tab, setTab] = useState<ContentTab>("worlds");
  // The profile the running import is for.
  const [busyId, setBusyId] = useState<string | null>(null);
  const [failures, setFailures] = useState<Failures>(() => new Map());
  // Changes when the selected profile's lists need loading again.
  const [revision, setRevision] = useState(0);
  const [wasPlayingId, setWasPlayingId] = useState(playingId);
  const running = useRef(false);
  const shown = useRef(0);
  const selected = useRef(profileId);
  useLayoutEffect(() => {
    selected.current = profileId;
  }, [profileId]);

  if (wasPlayingId !== playingId) {
    setWasPlayingId(playingId);
    if (wasPlayingId !== null && failures.get(wasPlayingId)?.kind === "playing") {
      setFailures((current) => without(current, wasPlayingId));
    }
  }

  const fail = (id: string, kind: ContentErrorKind) => {
    shown.current += 1;
    const failure = { kind, shown: shown.current };
    setFailures((current) => new Map(current).set(id, failure));
  };

  const run = (call: (profileId: string) => Promise<ImportResult | null>) => {
    if (profileId === null || running.current) return;
    if (profileId === playingId) {
      fail(profileId, "playing");
      return;
    }
    running.current = true;
    setBusyId(profileId);
    setFailures((current) => without(current, profileId));
    call(profileId)
      .then(
        (result) => {
          if (result === null) return;
          const [first] = result.failures;
          if (first !== undefined) fail(profileId, first);
          if (selected.current !== profileId) return;
          setRevision((current) => current + 1);
          const added = tabFor(result.added);
          if (added !== null) setTab(added);
        },
        (kind: ContentErrorKind) => {
          fail(profileId, kind);
          if (selected.current === profileId) setRevision((current) => current + 1);
        },
      )
      .finally(() => {
        running.current = false;
        setBusyId(null);
      });
  };

  const start = () => run(contentImport);
  /** As {@link start}, for the files just dropped on the window. */
  const startDropped = () => run(contentImportDropped);

  const failure = profileId === null ? null : (failures.get(profileId) ?? null);

  const busy = busyId !== null;
  // Whether the running import is for the selected profile.
  const importing = busy && busyId === profileId;

  return { tab, setTab, busy, busyId, importing, failure, revision, start, startDropped };
}

export type ImportControl = ReturnType<typeof useImport>;
