import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { gameCheck, gameLaunch, gameStop, type GameErrorKind, type GameState } from "../ipc/game";
import { gameEndLines, launchFailure, STOP_FAILED } from "../library/profileText";
import { GameLog } from "./gameLog";
import type { GameCheck, GameSession } from "./gameView";

/** How often a game this app didn't start is checked, so the header learns when it ends. */
export const PLAYING_POLL_MS = 2_000;

/**
 * A line under one profile's header: how its game ended, or why starting or stopping it failed. `crashed` marks the
 * line for a crash, which leads to the log.
 */
export type GameNotice = { profileId: string; line: string; crashed: boolean };

/** A launch the check refused; `id` tells one refusal from the next. */
export type GameRefusal = { profileId: string; id: number };

/** A refused launch's kind as the check's state. A refusal for a running game doesn't say whose. */
function refusedState(kind: GameErrorKind): GameState | null {
  switch (kind) {
    case "playing":
      return { state: "playing", profileId: "" };
    case "no_version":
    case "not_installed":
    case "no_recipe":
    case "engine_missing":
    case "files_missing":
    case "files_wrong":
      return { state: kind };
    default:
      return null;
  }
}

/**
 * The frame's one game: the shown profile's game check, starting and stopping a game, and following it until it
 * ends. It lives in the frame so that switching profiles or places never ends a game. The check runs again when
 * `profileId` or `checkKey` changes and after each game, and every {@link PLAYING_POLL_MS} while a game this app
 * didn't start runs. It keeps the log of the game it started last until the next Play.
 */
export function useGameSession(profileId: string | null, checkKey: string) {
  const [session, setSessionState] = useState<GameSession>({ status: "idle" });
  const [check, setCheck] = useState<GameCheck>({ status: "loading", profileId });
  const [notice, setNotice] = useState<GameNotice | null>(null);
  const [refusal, setRefusal] = useState<GameRefusal | null>(null);
  const [checks, setChecks] = useState(0);
  const [log] = useState(() => new GameLog());
  // Only the owner, so lines arriving redraw the open log and not the frame.
  const logOwner = useSyncExternalStore(log.subscribe, log.owner);
  // A slow check is not asked again on top of itself by the poll.
  const checking = useRef(false);
  // Refs, not state: two clicks can land before React re-renders, and callbacks need the session as it is now.
  const current = useRef<GameSession>(session);
  // Bumped when a game starts or ends, so the slower of a stop and the game's own end does nothing.
  const run = useRef(0);
  // The key a launch's refusal answers for: the launch ran the check just now.
  const latestKey = useRef(checkKey);

  const setSession = useCallback((next: GameSession) => {
    current.current = next;
    setSessionState(next);
  }, []);

  const end = useCallback(() => {
    run.current += 1;
    setSession({ status: "idle" });
    setChecks((count) => count + 1);
  }, [setSession]);

  useEffect(() => {
    latestKey.current = checkKey;
    if (profileId === null) return;
    let overtaken = false;
    checking.current = true;
    gameCheck(profileId).then(
      (state) => {
        if (overtaken) return;
        checking.current = false;
        setCheck({ status: "ready", profileId, key: checkKey, state });
        const now = current.current;
        if (state.state === "playing") {
          if (now.status === "idle") {
            run.current += 1;
            setSession({ status: "playing", profileId: state.profileId, attached: false });
          }
        } else if ((now.status === "playing" || now.status === "stopping") && !now.attached) {
          run.current += 1;
          setSession({ status: "idle" });
        }
      },
      (kind: GameErrorKind) => {
        if (overtaken) return;
        checking.current = false;
        setCheck({ status: "error", profileId, kind });
      },
    );
    return () => {
      overtaken = true;
      checking.current = false;
    };
  }, [profileId, checkKey, checks, setSession]);

  const watching = (session.status === "playing" || session.status === "stopping") && !session.attached;
  useEffect(() => {
    if (!watching) return;
    const timer = setInterval(() => {
      if (!checking.current) setChecks((count) => count + 1);
    }, PLAYING_POLL_MS);
    return () => clearInterval(timer);
  }, [watching]);

  const launch = useCallback(
    (id: string) => {
      if (current.current.status !== "idle") return;
      const mine = ++run.current;
      setNotice(null);
      log.clear();
      setSession({ status: "starting", profileId: id });
      const started = () => {
        if (run.current !== mine) return;
        log.begin(id, mine);
        if (current.current.status === "starting") {
          setSession({ status: "playing", profileId: id, attached: true });
        }
      };
      gameLaunch(id, (event) => {
        if (run.current !== mine) return;
        // A game that wrote or ended has run, whether or not `started` came first.
        if (event.event !== "started") log.begin(id, mine);
        if (event.event === "started") started();
        if (event.event === "log") log.append(event.lines);
        if (event.event === "exited") {
          const line = gameEndLines[event.outcome];
          setNotice(line === null ? null : { profileId: id, line, crashed: event.outcome === "crashed" });
          end();
        }
      }).then(started, (kind: GameErrorKind) => {
        if (run.current !== mine) return;
        const state = refusedState(kind);
        if (state) {
          setCheck({ status: "ready", profileId: id, key: latestKey.current, state });
          setRefusal({ profileId: id, id: mine });
        } else setNotice({ profileId: id, line: launchFailure(kind), crashed: false });
        end();
      });
    },
    [end, log, setSession],
  );

  const stop = useCallback(() => {
    const now = current.current;
    if (now.status !== "playing") return;
    const mine = run.current;
    setNotice(null);
    setSession({ ...now, status: "stopping" });
    gameStop().then(
      () => {
        if (run.current === mine) end();
      },
      () => {
        if (run.current !== mine) return;
        setSession(now);
        setNotice({ profileId: now.profileId, line: STOP_FAILED, crashed: false });
      },
    );
  }, [end, setSession]);

  return { session, check, notice, refusal, launch, stop, log, logOwner };
}
