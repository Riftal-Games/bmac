import { useLayoutEffect, useRef, useState } from "react";
import { contentImport, type Added, type ContentErrorKind } from "../ipc/content";
import type { ContentTab } from "./ContentTabs";

/** `shown` counts the lines shown, so the same failure twice is announced twice. */
type Failure = { kind: ContentErrorKind; shown: number };
// By profile id.
type Failures = ReadonlyMap<string, Failure>;

function without(failures: Failures, id: string): Failures {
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
 * The content tabs' chosen tab and their one import. `profileId` is the selected profile and `playingId` the one whose
 * game runs. The owner must outlive the tabs: a second import would wait behind the first with no window to show for
 * it. A failure stays with its profile until that profile's next import, or its game's end for a `playing` one. An
 * answer for a profile that isn't selected changes no tab; that profile's lists load when it is selected.
 */
export function useImport(profileId: string | null, playingId: string | null) {
  const [tab, setTab] = useState<ContentTab>("worlds");
  const [busy, setBusy] = useState(false);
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

  const start = () => {
    if (profileId === null || running.current) return;
    if (profileId === playingId) {
      fail(profileId, "playing");
      return;
    }
    running.current = true;
    setBusy(true);
    setFailures((current) => without(current, profileId));
    contentImport(profileId)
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
        setBusy(false);
      });
  };

  const failure = profileId === null ? null : (failures.get(profileId) ?? null);

  return { tab, setTab, busy, failure, revision, start };
}

export type ImportControl = ReturnType<typeof useImport>;
