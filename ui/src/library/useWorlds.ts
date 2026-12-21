import { useCallback, useEffect, useState } from "react";
import { contentWorlds, type ContentErrorKind, type World } from "../ipc/content";
import type { Loaded } from "./useLoad";

type Request = { profileId: string; playing: boolean; selection: number; attempt: number };

/**
 * The worlds of profile `profileId`. They load when the profile is selected, showing loading until they come, and
 * again when its game ends (`playing` turns false), keeping the list on screen until the new one comes, since a game
 * saves its worlds as it quits. `retry` shows loading first. Only the newest request's answer is kept.
 */
export function useWorlds(profileId: string, playing: boolean) {
  const [request, setRequest] = useState<Request>({ profileId, playing, selection: 0, attempt: 0 });
  const [answer, setAnswer] = useState<{ selection: number; loaded: Loaded<World[], ContentErrorKind> } | null>(null);

  // Adjusted while rendering, so a newly selected profile never draws a frame with the last profile's worlds.
  if (request.profileId !== profileId || request.playing !== playing) {
    const selected = request.profileId !== profileId;
    const ended = !selected && request.playing && !playing;
    setRequest({
      profileId,
      playing,
      selection: request.selection + (selected ? 1 : 0),
      attempt: request.attempt + (ended ? 1 : 0),
    });
  }

  const { selection, attempt } = request;
  useEffect(() => {
    let overtaken = false;
    contentWorlds(profileId).then(
      (worlds) => {
        if (!overtaken) setAnswer({ selection, loaded: { status: "ready", value: worlds } });
      },
      (kind: ContentErrorKind) => {
        if (!overtaken) setAnswer({ selection, loaded: { status: "error", kind } });
      },
    );
    return () => {
      overtaken = true;
    };
  }, [profileId, selection, attempt]);

  const retry = useCallback(() => {
    setAnswer(null);
    setRequest((current) => ({ ...current, attempt: current.attempt + 1 }));
  }, []);

  const state: Loaded<World[], ContentErrorKind> =
    answer !== null && answer.selection === selection ? answer.loaded : { status: "loading" };
  return { state, retry };
}
