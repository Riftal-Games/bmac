import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { PLAYING_POLL_MS } from "../game/useGameSession";
import { Library } from "./Library";

const { invoke, channels } = vi.hoisted(() => ({
  invoke: vi.fn(),
  channels: [] as { onmessage: (message: unknown) => void }[],
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
  Channel: class {
    onmessage: (message: unknown) => void = () => {};
    constructor() {
      channels.push(this);
    }
  },
}));

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative builds", version: "1.21.80.03" },
  { id: "p3", name: "Fresh", version: null },
];

type Check = (profileId: string) => Promise<unknown>;

function backend({
  check = async (): Promise<unknown> => ({ state: "ready" }),
  launch = (): Promise<unknown> => new Promise(() => {}),
  stop = async (): Promise<unknown> => true,
  list = () => profiles,
  setVersion = (): Promise<unknown> => new Promise(() => {}),
}: {
  check?: Check;
  launch?: () => Promise<unknown>;
  stop?: () => Promise<unknown>;
  list?: () => unknown[];
  setVersion?: (id: string, version: string) => Promise<unknown>;
} = {}) {
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case "app_version":
        return Promise.resolve("1.2.3");
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return Promise.resolve(list());
      case "profiles_set_version":
        return setVersion(String(args?.id), String(args?.version));
      case "versions_installed":
        return Promise.resolve([{ name: "1.21.80.03" }, { name: "1.21.72.01" }]);
      case "versions_remote":
        return Promise.resolve([]);
      case "content_worlds":
        return Promise.resolve([]);
      case "game_check":
        return check(String(args?.profileId));
      case "game_launch":
        return launch();
      case "game_stop":
        return stop();
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const main = () => screen.getByTestId("profile-pane");
const nav = () => screen.getByRole("navigation", { name: "Library" });
const sidebarItem = (name: string) => within(nav()).getByRole("button", { name });
const mainButton = (name: string) => within(main()).getByRole("button", { name });
const findMainButton = (name: string) => within(main()).findByRole("button", { name });
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);
const send = (message: object) => act(() => channels.at(-1)!.onmessage(message));

/**
 * Waits until the poll for a game this app didn't start is set (or cleared). A check's answer lands outside act, so
 * the header can show Stop or Play before React runs the effect that starts or stops the poll; moving the fake clock
 * in that gap misses the poll, or ticks one that is about to stop. Only the poll's setInterval is faked.
 */
const pollRunning = (running: boolean) => vi.waitFor(() => expect(vi.getTimerCount()).toBe(running ? 1 : 0));

async function enabledPlay() {
  const play = await findMainButton("Play");
  await vi.waitFor(() => expect(play).not.toHaveAttribute("aria-disabled"));
  return play;
}

async function chooseVersion(version: string) {
  await userEvent.click(await within(main()).findByRole("combobox"));
  await userEvent.click(await screen.findByRole("option", { name: version }));
}

async function startPlaying() {
  await userEvent.click(await enabledPlay());
  send({ event: "started" });
  return findMainButton("Stop");
}

describe("Play and Stop", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("enables Play once the profile's game check is ready", async () => {
    backend();
    render(<Library />);

    const play = await enabledPlay();

    expect(play).not.toHaveAccessibleDescription();
    expect(calls("game_check")).toContainEqual(["game_check", { profileId: "p1" }]);
  });

  it.each([
    ["no_recipe", "This version can't be played yet"],
    ["engine_missing", "Playing isn't available yet"],
  ])("keeps Play greyed for %s, with %j in its tooltip", async (state, reason) => {
    backend({ check: async () => ({ state }) });
    render(<Library />);

    const play = await findMainButton("Play");
    await vi.waitFor(() => expect(play).toHaveAccessibleDescription(reason));
    expect(play).toHaveAttribute("aria-disabled", "true");

    await userEvent.click(play);

    expect(await screen.findByRole("tooltip")).toHaveTextContent(reason);
    expect(screen.getByTestId("download-announcer")).toHaveTextContent(reason);
    expect(calls("game_launch")).toHaveLength(0);
  });

  it("says Minecraft is already running while another profile's game runs", async () => {
    backend({ check: async () => ({ state: "playing", profileId: "p2" }) });
    render(<Library />);

    const play = await findMainButton("Play");
    await vi.waitFor(() => expect(play).toHaveAccessibleDescription("Minecraft is already running"));
    expect(play).toHaveAttribute("aria-disabled", "true");
    expect(sidebarItem("Creative builds")).toHaveAccessibleDescription("1.21.80.03 · Playing");
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.72.01");
  });

  it("launches once, stays busy until started, then offers Stop and says Playing in the sidebar", async () => {
    backend();
    render(<Library />);
    const play = await enabledPlay();

    await userEvent.click(play);
    await userEvent.click(play);

    expect(calls("game_launch")).toEqual([["game_launch", { profileId: "p1", onEvent: channels[0] }]]);
    expect(play).toHaveAttribute("aria-busy", "true");
    expect(play).toHaveAttribute("aria-disabled", "true");
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.72.01");

    send({ event: "started" });

    const stop = mainButton("Stop");
    expect(stop).toBe(play);
    expect(stop).not.toHaveAttribute("aria-disabled");
    expect(stop).not.toHaveAttribute("aria-busy");
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.72.01 · Playing");
  });

  it("shows Stopping until the stop returns, ignoring clicks, then Play and a fresh check", async () => {
    const stopped = deferred<unknown>();
    backend({ stop: () => stopped.promise });
    render(<Library />);
    const stop = await startPlaying();

    await userEvent.click(stop);
    await userEvent.click(stop);

    expect(calls("game_stop")).toEqual([["game_stop"]]);
    expect(mainButton("Stopping")).toHaveAttribute("aria-busy", "true");
    expect(mainButton("Stopping")).toHaveAttribute("aria-disabled", "true");
    const checks = calls("game_check").length;

    await act(async () => stopped.resolve(true));

    await vi.waitFor(() => expect(mainButton("Play")).not.toHaveAttribute("aria-disabled"));
    expect(calls("game_check").length).toBeGreaterThan(checks);
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.72.01");
  });

  it("returns to Play when the game exits, and runs the check again", async () => {
    backend();
    render(<Library />);
    await startPlaying();
    const checks = calls("game_check").length;

    send({ event: "exited", outcome: "quit" });

    await vi.waitFor(() => expect(mainButton("Play")).not.toHaveAttribute("aria-disabled"));
    await vi.waitFor(() => expect(calls("game_check").length).toBe(checks + 1));
    expect(within(main()).queryByRole("alert")).toBeNull();
    expect(calls("game_stop")).toHaveLength(0);
  });

  it("loads the profile's worlds again when its game ends, and not when it starts", async () => {
    backend();
    render(<Library />);
    await vi.waitFor(() => expect(calls("content_worlds")).toEqual([["content_worlds", { profileId: "p1" }]]));
    await startPlaying();
    expect(calls("content_worlds")).toHaveLength(1);

    send({ event: "exited", outcome: "quit" });

    await vi.waitFor(() => expect(calls("content_worlds")).toHaveLength(2));
    expect(calls("content_worlds")[1]).toEqual(["content_worlds", { profileId: "p1" }]);
  });

  it.each([
    ["crashed", "The game closed unexpectedly"],
    ["incompatible", "This version can't be played on this Mac"],
  ])("shows one line when the game ends %s", async (outcome, line) => {
    backend();
    render(<Library />);
    await startPlaying();

    send({ event: "exited", outcome });

    const alert = await within(main()).findByRole("alert");
    expect(alert).toHaveTextContent(new RegExp(`^${line}$`));
    expect(within(main()).getAllByText(line)).toHaveLength(1);
  });

  it.each(["quit", "stopped"])("shows nothing when the game ends %s", async (outcome) => {
    backend();
    render(<Library />);
    await startPlaying();

    send({ event: "exited", outcome });

    await findMainButton("Play");
    expect(within(main()).queryByRole("alert")).toBeNull();
    expect(screen.queryByText(/unexpectedly|can't be played/)).toBeNull();
  });

  it("keeps the game running across profiles and places, never stopping it", async () => {
    backend();
    render(<Library />);
    await startPlaying();

    await userEvent.click(sidebarItem("Creative builds"));
    const other = await findMainButton("Play");
    expect(other).toHaveAttribute("aria-disabled", "true");
    expect(other).toHaveAccessibleDescription("Minecraft is already running");
    await userEvent.click(sidebarItem("Settings"));
    await userEvent.click(sidebarItem("Survival"));

    expect(await findMainButton("Stop")).not.toHaveAttribute("aria-disabled");
    expect(calls("game_stop")).toHaveLength(0);
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.72.01 · Playing");
  });

  it("restores Stop on mount for a game already running, and Play once it ends", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    let running = true;
    backend({ check: async () => (running ? { state: "playing", profileId: "p1" } : { state: "ready" }) });
    render(<Library />);

    expect(await findMainButton("Stop")).not.toHaveAttribute("aria-disabled");
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.72.01 · Playing");
    await pollRunning(true);
    const checks = calls("game_check").length;

    act(() => vi.advanceTimersByTime(PLAYING_POLL_MS));
    await vi.waitFor(() => expect(calls("game_check").length).toBe(checks + 1));
    // Let that check answer: a poll while it runs is skipped.
    await act(async () => {});
    expect(mainButton("Stop")).toBeInTheDocument();

    running = false;
    act(() => vi.advanceTimersByTime(PLAYING_POLL_MS));

    await vi.waitFor(() => expect(mainButton("Play")).not.toHaveAttribute("aria-disabled"));
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.72.01");
    await pollRunning(false);
    const settled = calls("game_check").length;
    act(() => vi.advanceTimersByTime(PLAYING_POLL_MS * 3));
    expect(calls("game_check")).toHaveLength(settled);
  });

  it("stops a restored game with Stop", async () => {
    let running = true;
    backend({
      check: async () => (running ? { state: "playing", profileId: "p1" } : { state: "ready" }),
      stop: async () => {
        running = false;
        return true;
      },
    });
    render(<Library />);

    fireEvent.click(await findMainButton("Stop"));

    expect(calls("game_stop")).toHaveLength(1);
    await vi.waitFor(() => expect(mainButton("Play")).not.toHaveAttribute("aria-disabled"));
  });

  it("puts a refused launch back to the check's state, with its reason in the tooltip", async () => {
    let state = "ready";
    backend({
      check: async () => ({ state }),
      launch: async () => {
        state = "no_recipe";
        return Promise.reject("no_recipe");
      },
    });
    render(<Library />);

    await userEvent.click(await enabledPlay());

    const play = mainButton("Play");
    await vi.waitFor(() => expect(play).toHaveAttribute("aria-disabled", "true"));
    expect(play).not.toHaveAttribute("aria-busy");
    // Radix points an open tooltip's trigger at the tooltip, which holds the reason twice.
    expect(play).toHaveAccessibleDescription(/^This version can't be played yet/);
    expect(await screen.findByRole("tooltip")).toHaveTextContent("This version can't be played yet");
    expect(within(main()).queryByRole("alert")).toBeNull();
  });

  it("doesn't load the worlds again when a launch is refused before the game starts", async () => {
    const refused = deferred<unknown>();
    backend({ launch: () => refused.promise });
    render(<Library />);
    await vi.waitFor(() => expect(calls("content_worlds")).toHaveLength(1));

    await userEvent.click(await enabledPlay());
    await vi.waitFor(() => expect(mainButton("Play")).toHaveAttribute("aria-busy", "true"));
    await act(async () => refused.reject("no_recipe"));

    await vi.waitFor(() => expect(mainButton("Play")).not.toHaveAttribute("aria-busy"));
    expect(calls("game_launch")).toHaveLength(1);
    expect(calls("content_worlds")).toHaveLength(1);
  });

  it("says Minecraft is already running when the launch finds another game", async () => {
    let check: unknown = { state: "ready" };
    backend({
      check: async () => check,
      launch: async () => {
        check = { state: "playing", profileId: "p2" };
        return Promise.reject("playing");
      },
    });
    render(<Library />);

    await userEvent.click(await enabledPlay());

    const play = mainButton("Play");
    await vi.waitFor(() => expect(play).toHaveAccessibleDescription(/^Minecraft is already running/));
    expect(play).toHaveAttribute("aria-disabled", "true");
    expect(await screen.findByRole("tooltip")).toHaveTextContent("Minecraft is already running");
    await vi.waitFor(() => expect(sidebarItem("Creative builds")).toHaveAccessibleDescription("1.21.80.03 · Playing"));
  });

  it("shows one line when the launch fails for another reason, and keeps Play", async () => {
    backend({ launch: async () => Promise.reject("disk") });
    render(<Library />);

    await userEvent.click(await enabledPlay());

    const alert = await within(main()).findByRole("alert");
    expect(alert).toHaveTextContent(/^Couldn't start the game\. Try again\.$/);
    expect(mainButton("Play")).not.toHaveAttribute("aria-disabled");
  });

  it("keeps Stop with one line when the stop fails", async () => {
    backend({ stop: async () => Promise.reject("forbidden") });
    render(<Library />);
    const stop = await startPlaying();

    await userEvent.click(stop);

    const alert = await within(main()).findByRole("alert");
    expect(alert).toHaveTextContent(/^Couldn't stop the game\. Try again\.$/);
    expect(mainButton("Stop")).not.toHaveAttribute("aria-disabled");
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.72.01 · Playing");
  });

  it("marks the greyed Play busy while the first check runs", async () => {
    const answer = deferred<unknown>();
    backend({ check: () => answer.promise });
    render(<Library />);

    const play = await findMainButton("Play");
    expect(play).toHaveAttribute("aria-busy", "true");
    expect(play).toHaveAttribute("aria-disabled", "true");

    await act(async () => answer.resolve({ state: "ready" }));

    await vi.waitFor(() => expect(play).not.toHaveAttribute("aria-busy"));
    expect(play).not.toHaveAttribute("aria-disabled");
  });

  it("launches once when two presses land before a render", async () => {
    backend();
    render(<Library />);
    const play = await enabledPlay();

    act(() => {
      play.click();
      play.click();
    });

    expect(calls("game_launch")).toHaveLength(1);
    expect(play).toHaveAttribute("aria-busy", "true");
  });

  it("returns to Play once when the game exits while the stop is still pending", async () => {
    const stopped = deferred<unknown>();
    backend({ stop: () => stopped.promise });
    render(<Library />);
    await userEvent.click(await startPlaying());
    expect(mainButton("Stopping")).toHaveAttribute("aria-busy", "true");

    send({ event: "exited", outcome: "stopped" });

    await vi.waitFor(() => expect(mainButton("Play")).not.toHaveAttribute("aria-disabled"));
    const checks = calls("game_check").length;
    await act(async () => stopped.resolve(true));

    expect(mainButton("Play")).not.toHaveAttribute("aria-disabled");
    expect(calls("game_check")).toHaveLength(checks);
    expect(calls("game_stop")).toHaveLength(1);
    expect(within(main()).queryByRole("alert")).toBeNull();
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.72.01");
  });

  it("stops watching a restored game when the frame unmounts", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    backend({ check: async () => ({ state: "playing", profileId: "p1" }) });
    const { unmount } = render(<Library />);
    await findMainButton("Stop");
    await pollRunning(true);
    const checks = calls("game_check").length;

    unmount();
    act(() => vi.advanceTimersByTime(PLAYING_POLL_MS * 3));

    expect(calls("game_check")).toHaveLength(checks);
    expect(calls("game_stop")).toHaveLength(0);
  });

  it("skips a poll while the last check is still running", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    let answers = 0;
    backend({
      check: () => (answers++ === 0 ? Promise.resolve({ state: "playing", profileId: "p1" }) : new Promise(() => {})),
    });
    render(<Library />);
    await findMainButton("Stop");
    await pollRunning(true);
    const checks = calls("game_check").length;

    act(() => vi.advanceTimersByTime(PLAYING_POLL_MS));
    await vi.waitFor(() => expect(calls("game_check")).toHaveLength(checks + 1));
    act(() => vi.advanceTimersByTime(PLAYING_POLL_MS * 3));

    expect(calls("game_check")).toHaveLength(checks + 1);
    expect(mainButton("Stop")).toBeInTheDocument();
  });

  it("opens the refusal's tooltip only on the profile whose launch was refused", async () => {
    const launched = deferred<unknown>();
    let state = "ready";
    backend({ check: async () => ({ state }), launch: () => launched.promise });
    render(<Library />);
    await userEvent.click(await enabledPlay());

    await userEvent.click(sidebarItem("Creative builds"));
    const other = await findMainButton("Play");
    state = "no_recipe";
    await act(async () => launched.reject("no_recipe"));

    await vi.waitFor(() => expect(other).toHaveAccessibleDescription("This version can't be played yet"));
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  describe("after a version is chosen", () => {
    const fresh = { id: "p3", name: "Fresh", version: null };

    it("checks the game again once the save lands, and shows that answer", async () => {
      let stored: string | null = null;
      const save = deferred<unknown>();
      backend({
        list: () => [...profiles.slice(0, 2), { ...fresh, version: stored }],
        // The backend reads the stored profile, so a check before the save lands finds no version.
        check: async () => (stored === null ? { state: "no_version" } : { state: "ready" }),
        setVersion: () => save.promise,
      });
      render(<Library />);
      await userEvent.click(await within(nav()).findByRole("button", { name: "Fresh" }));
      await chooseVersion("1.21.80.03");

      const pending = await findMainButton("Play");
      await vi.waitFor(() => expect(pending).toHaveAccessibleDescription("Playing isn't available yet"));
      expect(calls("profiles_set_version")).toEqual([["profiles_set_version", { id: "p3", version: "1.21.80.03" }]]);

      stored = "1.21.80.03";
      await act(async () => save.resolve({ ...fresh, version: stored }));

      await enabledPlay();
      expect(mainButton("Play")).not.toHaveAccessibleDescription();
    });

    it("ignores an answer from a check that started before the save landed", async () => {
      let stored: string | null = null;
      const save = deferred<unknown>();
      const early = deferred<unknown>();
      backend({
        list: () => [...profiles.slice(0, 2), { ...fresh, version: stored }],
        check: async (id) => {
          if (id !== "p3") return { state: "ready" };
          if (stored === null && calls("profiles_set_version").length > 0) return early.promise;
          return stored === null ? { state: "no_version" } : { state: "ready" };
        },
        setVersion: () => save.promise,
      });
      render(<Library />);
      await userEvent.click(await within(nav()).findByRole("button", { name: "Fresh" }));
      await chooseVersion("1.21.80.03");
      stored = "1.21.80.03";
      await act(async () => save.resolve({ ...fresh, version: stored }));
      const play = await enabledPlay();

      await act(async () => early.resolve({ state: "no_version" }));

      expect(play).not.toHaveAttribute("aria-disabled");
      expect(mainButton("Play")).not.toHaveAccessibleDescription();
    });

    it("does not keep a ready answer for the chosen version when the save fails", async () => {
      let saving = false;
      const save = deferred<unknown>();
      backend({
        // The chosen version is ready while its save runs; bmac can't start the stored one.
        check: async (id) => (id === "p1" && !saving ? { state: "no_recipe" } : { state: "ready" }),
        setVersion: () => {
          saving = true;
          return save.promise;
        },
      });
      render(<Library />);
      await vi.waitFor(() => expect(mainButton("Play")).toHaveAccessibleDescription("This version can't be played yet"));
      await chooseVersion("1.21.80.03");
      await enabledPlay();

      saving = false;
      await act(async () => save.reject("disk"));

      await vi.waitFor(() => expect(mainButton("Play")).toHaveAccessibleDescription("This version can't be played yet"));
      expect(mainButton("Play")).toHaveAttribute("aria-disabled", "true");
      expect(within(main()).getByRole("combobox")).toHaveAccessibleName("Version 1.21.72.01");
    });
  });
});
