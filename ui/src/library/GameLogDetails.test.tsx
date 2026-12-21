import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi, type MockInstance } from "vitest";
import { MAX_LOG_LINES } from "../game/gameLog";
import { Library } from "./Library";

const { invoke, channels, chunkRenders } = vi.hoisted(() => ({
  invoke: vi.fn(),
  channels: [] as { onmessage: (message: unknown) => void }[],
  chunkRenders: { count: 0 },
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
// Counts each time a chunk of lines is drawn, to show a new batch leaves the earlier ones alone.
vi.mock("./LogLines", async (importOriginal) => {
  const original = await importOriginal<typeof import("./LogLines")>();
  return {
    ...original,
    LogLines: (props: Parameters<typeof original.LogLines>[0]) => {
      chunkRenders.count += 1;
      return original.LogLines(props);
    },
  };
});

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative builds", version: "1.21.80.03" },
];

function backend({ launch = (): Promise<unknown> => new Promise(() => {}) } = {}) {
  invoke.mockImplementation((command: string) => {
    switch (command) {
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return Promise.resolve(profiles);
      case "versions_installed":
        return Promise.resolve([{ name: "1.21.80.03" }, { name: "1.21.72.01" }]);
      case "versions_remote":
        return Promise.resolve([]);
      case "content_worlds":
        return Promise.resolve([]);
      case "game_check":
        return Promise.resolve({ state: "ready" });
      case "game_launch":
        return launch();
      case "game_stop":
        return Promise.resolve(true);
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
}

const main = () => screen.getByTestId("profile-pane");
const nav = () => screen.getByRole("navigation", { name: "Library" });
const details = () => within(main()).getByRole("button", { name: "Details" });
const queryDetails = () => within(main()).queryByRole("button", { name: "Details" });
const logRegion = () => within(main()).getByRole("log", { name: "Game log" });
const shownLines = () => Array.from(logRegion().querySelectorAll("[data-log-line]"), (line) => line.textContent);
const send = (message: object) => act(() => channels.at(-1)!.onmessage(message));
const log = (...lines: string[]) => send({ event: "log", lines });

async function play() {
  const button = await within(main()).findByRole("button", { name: "Play" });
  await vi.waitFor(() => expect(button).not.toHaveAttribute("aria-disabled"));
  await userEvent.click(button);
}

async function startPlaying() {
  await play();
  send({ event: "started" });
  await within(main()).findByRole("button", { name: "Stop" });
}

/** Gives the open log a layout, which jsdom lacks: `height` of content in a 100px-high box. */
function layout(region: HTMLElement, height: () => number) {
  let top = 0;
  Object.defineProperty(region, "clientHeight", { configurable: true, get: () => 100 });
  Object.defineProperty(region, "scrollHeight", { configurable: true, get: height });
  Object.defineProperty(region, "scrollTop", {
    configurable: true,
    get: () => top,
    set: (value: number) => {
      top = Math.max(0, Math.min(value, height() - 100));
    },
  });
  const scrollTo = (value: number) => {
    region.scrollTop = value;
    fireEvent.scroll(region);
  };
  return { top: () => top, scrollTo };
}

/** Puts each chunk of the open log below the lines before it, 10px a line, as a layout would. */
function chunkTops() {
  const original = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetTop")!;
  Object.defineProperty(HTMLElement.prototype, "offsetTop", {
    configurable: true,
    get(this: HTMLElement) {
      if (this.dataset.chunk === undefined) return 0;
      let lines = 0;
      for (let before = this.previousElementSibling; before; before = before.previousElementSibling) {
        lines += before.querySelectorAll("[data-log-line]").length;
      }
      return lines * 10;
    },
  });
  return () => Object.defineProperty(HTMLElement.prototype, "offsetTop", original);
}

describe("the running game's log behind Details", () => {
  let scrollTo: MockInstance<typeof window.scrollTo>;

  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
    // Motion restores the page's scroll after measuring an `auto` height, and jsdom has no window.scrollTo.
    scrollTo = vi.spyOn(window, "scrollTo").mockImplementation(() => {});
  });

  afterAll(() => {
    scrollTo.mockRestore();
  });

  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
    chunkRenders.count = 0;
  });

  it("shows nothing about the log before a game runs", async () => {
    backend();
    render(<Library />);

    await within(main()).findByRole("button", { name: "Play" });

    expect(queryDetails()).toBeNull();
    expect(within(main()).queryByRole("log")).toBeNull();
  });

  it("offers a collapsed Details once the game starts, and only on that profile", async () => {
    backend();
    render(<Library />);

    await play();
    expect(queryDetails()).toBeNull();
    send({ event: "started" });
    log("hello");

    expect(details()).toHaveAttribute("aria-expanded", "false");
    expect(within(main()).queryByRole("log")).toBeNull();
    expect(screen.queryByText("hello")).toBeNull();

    await userEvent.click(within(nav()).getByRole("button", { name: "Creative builds" }));
    await within(main()).findByRole("heading", { name: "Creative builds" });
    expect(queryDetails()).toBeNull();

    await userEvent.click(within(nav()).getByRole("button", { name: "Survival" }));
    await within(main()).findByRole("heading", { name: "Survival" });
    expect(details()).toHaveAttribute("aria-expanded", "false");
  });

  it("shows the lines as they arrive in a selectable monospace region, and keeps them across a collapse", async () => {
    backend();
    render(<Library />);
    await startPlaying();
    log("first", "second");

    await userEvent.click(details());

    expect(details()).toHaveAttribute("aria-expanded", "true");
    expect(details()).toHaveAttribute("aria-controls", logRegion().id);
    expect(logRegion()).toHaveClass("font-mono", "select-text");
    expect(logRegion()).toHaveAttribute("aria-live", "off");
    expect(shownLines()).toEqual(["first", "second"]);

    log("third");
    expect(shownLines()).toEqual(["first", "second", "third"]);

    await userEvent.click(details());
    expect(details()).toHaveAttribute("aria-expanded", "false");
    // The region leaves with its collapse.
    await vi.waitFor(() => expect(within(main()).queryByRole("log")).toBeNull());
    log("fourth");
    await userEvent.click(details());
    expect(shownLines()).toEqual(["first", "second", "third", "fourth"]);
  });

  it("keeps the log after the game ends, and forgets it at the next Play", async () => {
    backend();
    render(<Library />);
    await startPlaying();
    log("from the last game");
    send({ event: "exited", outcome: "quit" });

    await userEvent.click(details());
    expect(shownLines()).toEqual(["from the last game"]);

    await play();

    expect(queryDetails()).toBeNull();
    send({ event: "started" });
    await userEvent.click(details());
    expect(shownLines()).toEqual([]);
    expect(logRegion()).toHaveTextContent("No lines yet");
  });

  it("offers no Details when the launch is refused", async () => {
    backend({ launch: async () => Promise.reject("disk") });
    render(<Library />);

    await play();

    expect(await within(main()).findByRole("alert")).toHaveTextContent("Couldn't start the game. Try again.");
    expect(queryDetails()).toBeNull();
  });

  it(`keeps only the newest ${MAX_LOG_LINES} lines`, async () => {
    backend();
    render(<Library />);
    await startPlaying();
    await userEvent.click(details());

    for (let batch = 0; batch < 6; batch++) {
      log(...Array.from({ length: 1000 }, (_, i) => `line ${batch * 1000 + i}`));
    }

    const lines = shownLines();
    expect(lines).toHaveLength(MAX_LOG_LINES);
    expect(lines[0]).toBe("line 1000");
    expect(lines.at(-1)).toBe("line 5999");
  });

  it("follows the newest line unless the player has scrolled up, and resumes at the bottom", async () => {
    backend();
    render(<Library />);
    await startPlaying();
    await userEvent.click(details());
    const region = logRegion();
    // Each line is 10px high.
    const view = layout(region, () => region.querySelectorAll("[data-log-line]").length * 10);

    log(...Array.from({ length: 30 }, (_, i) => `a${i}`));
    expect(view.top()).toBe(200);

    view.scrollTo(50);
    log("b");
    expect(view.top()).toBe(50);

    view.scrollTo(210);
    log("c");
    expect(view.top()).toBe(220);
  });

  it("keeps the lines in view in place when the oldest are dropped while the player has scrolled up", async () => {
    const restore = chunkTops();
    try {
      backend();
      render(<Library />);
      await startPlaying();
      await userEvent.click(details());
      const region = logRegion();
      const view = layout(region, () => region.querySelectorAll("[data-log-line]").length * 10);
      const batch = (from: number, count: number) =>
        log(...Array.from({ length: count }, (_, i) => `line ${from + i}`));
      batch(0, MAX_LOG_LINES - 1000);
      batch(MAX_LOG_LINES - 1000, 990);

      view.scrollTo(1000);
      batch(MAX_LOG_LINES - 10, 30);

      // 20 lines of 10px went from the top, so the same lines stay in view.
      expect(shownLines()[0]).toBe("line 20");
      expect(view.top()).toBe(800);
    } finally {
      restore();
    }
  });

  it("draws each batch once: 2000 lines in 20 batches draw 20 chunks", async () => {
    backend();
    render(<Library />);
    await startPlaying();
    await userEvent.click(details());
    chunkRenders.count = 0;

    for (let batch = 0; batch < 20; batch++) {
      log(...Array.from({ length: 100 }, (_, i) => `line ${batch * 100 + i}`));
    }

    expect(shownLines()).toHaveLength(2000);
    expect(chunkRenders.count).toBe(20);
  });

  it("puts Details on the crash line, and it opens the log", async () => {
    backend();
    render(<Library />);
    await startPlaying();
    log("Segmentation fault");
    send({ event: "exited", outcome: "crashed" });

    const alert = await within(main()).findByRole("alert");
    expect(alert).toHaveTextContent(/^The game closed unexpectedly$/);
    const row = alert.parentElement!;
    const button = within(row).getByRole("button", { name: "Details" });
    expect(within(main()).getAllByRole("button", { name: "Details" })).toHaveLength(1);

    await userEvent.click(button);

    expect(button).toHaveAttribute("aria-expanded", "true");
    expect(shownLines()).toEqual(["Segmentation fault"]);
  });

  it("keeps Details off a line that isn't a crash", async () => {
    backend();
    render(<Library />);
    await startPlaying();
    send({ event: "exited", outcome: "incompatible" });

    const alert = await within(main()).findByRole("alert");
    expect(alert).toHaveTextContent(/^This version can't be played on this Mac$/);
    expect(within(alert).queryByRole("button", { name: "Details" })).toBeNull();
    expect(details()).toHaveAttribute("aria-expanded", "false");
  });
});
