import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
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

const NEWEST = "1.21.80.03";
const OLDEST = "1.21.60.10";

function deferred<T = void>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

let installed: string[];
let account: object;
let terms: object | string;
let deletion: ReturnType<typeof deferred<void>>;
let folder: ReturnType<typeof deferred<{ name: string } | null>>;
let setupHeld: ReturnType<typeof deferred<object>> | null;
let listHeld: ReturnType<typeof deferred<void>> | null;
// What each scrollIntoView was called on.
let scrolled: Element[];

beforeAll(() => {
  Element.prototype.hasPointerCapture ??= () => false;
  Element.prototype.releasePointerCapture ??= () => {};
  Element.prototype.scrollIntoView ??= () => {};
});

beforeEach(() => {
  installed = [NEWEST, OLDEST];
  account = { state: "signed_in", email: "player@example.com" };
  terms = { state: "not_required" };
  deletion = deferred();
  folder = deferred();
  setupHeld = null;
  listHeld = null;
  scrolled = [];
  channels.length = 0;
  vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(function (this: Element) {
    scrolled.push(this);
  });
  invoke.mockReset();
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case "google_status":
        return Promise.resolve(account);
      case "google_setup":
        if (setupHeld) return setupHeld.promise;
        return typeof terms === "string" ? Promise.reject(terms) : Promise.resolve(terms);
      case "google_sign_out":
        account = { state: "signed_out" };
        return Promise.resolve(account);
      case "profiles_list":
        return Promise.resolve([
          { id: "p1", name: "Survival", version: NEWEST, window: null },
          { id: "p2", name: "Creative", version: OLDEST, window: null },
        ]);
      case "versions_installed":
        return Promise.resolve(listHeld?.promise).then(() => installed.map((name) => ({ name })));
      case "profiles_create":
        return Promise.resolve({ id: "p3", name: args?.name, version: null, window: null });
      case "versions_delete":
        return deletion.promise.then(() => {
          installed = installed.filter((name) => name !== args?.name);
        });
      case "versions_import":
        return folder.promise.then((done) => {
          if (done) installed = [...installed, done.name];
          return done;
        });
      case "versions_remote":
        return Promise.resolve([{ name: NEWEST, code: 1, beta: false, runs_on_this_mac: true }]);
      case "versions_download":
        return new Promise(() => {});
      case "game_check":
        return Promise.resolve({ state: "ready" });
      default:
        return Promise.resolve([]);
    }
  });
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const nav = () => screen.getByRole("navigation", { name: "Library" });
const sidebarItem = (name: string) => within(nav()).getByRole("button", { name });
const section = () => screen.getByRole("region", { name: "Game versions" });
const importButton = () => within(section()).getByRole("button", { name: /^Import(ing)?$/ });
const main = () => screen.getByRole("main");

async function start() {
  render(<Library />);
  await within(nav()).findByRole("button", { name: "Survival" });
}
async function openSettings() {
  await start();
  await userEvent.click(sidebarItem("Settings"));
}
async function confirmDelete(version: string) {
  await userEvent.click(within(section()).getByRole("button", { name: `Delete ${version}` }));
  await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete" }));
}
async function importFolder() {
  await userEvent.click(importButton());
  await userEvent.click(screen.getByRole("menuitem", { name: "Version folder" }));
}

describe("the Window size sheet", () => {
  it("goes back from the sizes to Save on Shift+Tab", async () => {
    await start();
    await userEvent.click(screen.getByRole("button", { name: "Profile options" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Window size" }));
    const sheet = await screen.findByRole("dialog", { name: "Window size" });
    await vi.waitFor(() => expect(within(sheet).getByRole("radio", { name: "1280 × 720" })).toHaveFocus());

    await userEvent.tab({ shift: true });

    expect(within(sheet).getByRole("button", { name: "Save" })).toHaveFocus();
  });
});

describe("a failed or finished version delete or import", () => {
  const BUSY = "Busy right now. Try again in a moment.";
  const CHANGED = "The folder changed during the import. Try again.";
  const inPane = (line: HTMLElement) => scrolled.filter((element) => main().contains(element) && element.contains(line));
  const away = () => userEvent.click(sidebarItem("Survival"));
  const back = () => userEvent.click(sidebarItem("Settings"));

  it("drops a delete's line that was on screen once Settings is left", async () => {
    await openSettings();
    await confirmDelete(OLDEST);
    scrolled = [];
    await act(async () => deletion.reject("busy"));
    expect(inPane(screen.getByText(BUSY))).toHaveLength(1);

    await away();
    await back();

    expect(screen.queryByText(BUSY)).toBeNull();
  });

  it("holds a delete's line that Settings was left on before it could be shown", async () => {
    await openSettings();
    await confirmDelete(OLDEST);
    listHeld = deferred();
    await act(async () => deletion.reject("disk"));
    expect(screen.queryByRole("alert")).toBeNull();
    await away();
    await act(async () => listHeld!.resolve());
    scrolled = [];

    await back();

    expect(inPane(screen.getByRole("alert"))).toHaveLength(1);
    await away();
    await back();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it.each([
    ["delete", () => confirmDelete(OLDEST), () => deletion.reject("busy"), BUSY],
    ["import", importFolder, () => folder.reject("changed"), CHANGED],
  ])("shows a %s's line that came in away from Settings, in view, until it is left", async (_, begin, fail, text) => {
    await openSettings();
    await begin();
    await away();
    await act(async () => fail());
    scrolled = [];

    await back();

    expect(inPane(screen.getByText(text))).toHaveLength(1);
    await away();
    scrolled = [];
    await back();
    expect(screen.queryByText(text)).toBeNull();
    expect(scrolled.filter((element) => main().contains(element))).toEqual([]);
  });

  it("does not count a line as seen while a sheet covers it", async () => {
    await openSettings();
    await importFolder();
    await userEvent.click(sidebarItem("New profile"));
    const sheet = await screen.findByRole("dialog", { name: "New profile" });
    await act(async () => folder.reject("changed"));
    await userEvent.type(within(sheet).getByRole("textbox", { name: "Name" }), "Another");
    await userEvent.click(within(sheet).getByRole("button", { name: "Create" }));
    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    await back();

    expect(within(section()).getByText(CHANGED)).toBeInTheDocument();
    await away();
    await back();
    expect(screen.queryByText(CHANGED)).toBeNull();
  });

  it("counts a line as seen once the sheet over it closes", async () => {
    await openSettings();
    await importFolder();
    await userEvent.click(sidebarItem("New profile"));
    await screen.findByRole("dialog", { name: "New profile" });
    await act(async () => folder.reject("changed"));
    scrolled = [];
    await userEvent.keyboard("{Escape}");
    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    await vi.waitFor(() => expect(inPane(screen.getByText(CHANGED))).toHaveLength(1));
    await away();
    await back();
    expect(screen.queryByText(CHANGED)).toBeNull();
  });

  it.each([
    ["scrolled away", 900, true],
    ["stayed with the list", 100, false],
  ])("gives the next row focus after a delete when the player %s", async (_, rowTop, preventScroll) => {
    await openSettings();
    await confirmDelete(NEWEST);
    const box = (top: number, height: number) => ({ top, bottom: top + height }) as DOMRect;
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      return this.tagName === "MAIN" ? box(0, 400) : box(rowTop, 48);
    });
    const next = within(section()).getByRole("button", { name: `Delete ${OLDEST}` });
    const focus = vi.spyOn(next, "focus");

    await act(async () => deletion.resolve());

    expect(next).toHaveFocus();
    expect(focus.mock.calls).toEqual([[{ preventScroll }]]);
  });

  it("says a finished import once, to screen readers alone, and scrolls nothing", async () => {
    await openSettings();
    await importFolder();
    scrolled = [];
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await act(async () => folder.resolve({ name: "1.20.1.2" }));
    const announcer = screen.getByTestId("version-announcer");

    expect(screen.getByText("Imported 1.20.1.2")).toBe(announcer);
    expect(announcer).toHaveClass("sr-only");
    expect(scrolled.filter((element) => main().contains(element))).toEqual([]);

    await act(async () => vi.advanceTimersByTime(10_000));
    expect(announcer).toBeEmptyDOMElement();
  });

  it("says a finished delete once, and nothing for one that failed", async () => {
    await openSettings();
    await confirmDelete(OLDEST);
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await act(async () => deletion.resolve());
    const announcer = screen.getByTestId("version-announcer");
    expect(announcer).toHaveTextContent(`Deleted ${OLDEST}`);

    await act(async () => vi.advanceTimersByTime(10_000));
    expect(announcer).toBeEmptyDOMElement();

    vi.useRealTimers();
    deletion = deferred();
    await confirmDelete(NEWEST);
    await act(async () => deletion.reject("busy"));
    expect(announcer).toBeEmptyDOMElement();
  });
});

describe("Google Play's step in Settings", () => {
  const OFFLINE = "Couldn't set up Google Play. Check your internet connection, then try again.";

  it("stays away with a version installed until the player goes to import", async () => {
    terms = "network";
    await openSettings();
    expect(within(section()).queryByText(OFFLINE)).toBeNull();

    await userEvent.click(importButton());
    // The open menu's own item says why it is off, so the line waits for the menu to close.
    expect(screen.queryByText(OFFLINE, { selector: "section span > span" })).toBeNull();
    await userEvent.keyboard("{Escape}");

    expect(within(section()).getByText(OFFLINE)).toBeInTheDocument();
    expect(within(section()).getByRole("button", { name: "Retry" })).toBeInTheDocument();
  });

  it("stays away from a player who goes on to import a version folder", async () => {
    terms = "network";
    await openSettings();

    await importFolder();
    await act(async () => folder.resolve(null));

    expect(within(section()).queryByText(OFFLINE)).toBeNull();
    // The next visit to the menu, looked at and closed, brings it.
    await userEvent.click(importButton());
    await userEvent.keyboard("{Escape}");
    expect(within(section()).getByText(OFFLINE)).toBeInTheDocument();
  });

  it.each([
    ["while Settings is open", false],
    ["while the player is away", true],
  ])("shows how a Retry pressed before leaving ended, %s", async (_, away) => {
    terms = "network";
    await openSettings();
    await userEvent.click(importButton());
    await userEvent.keyboard("{Escape}");
    setupHeld = deferred();
    fireEvent.click(within(section()).getByRole("button", { name: "Retry" }));
    await userEvent.click(sidebarItem("Survival"));
    if (!away) await userEvent.click(sidebarItem("Settings"));
    await act(async () => setupHeld!.reject("network"));
    if (away) await userEvent.click(sidebarItem("Settings"));

    expect(within(section()).getByText(OFFLINE)).toBeInTheDocument();
    expect(within(section()).getByRole("button", { name: "Retry" })).toBeInTheDocument();

    await userEvent.click(sidebarItem("Survival"));
    await userEvent.click(sidebarItem("Settings"));
    expect(within(section()).queryByText(OFFLINE)).toBeNull();
  });

  it("shows at once with no version installed", async () => {
    terms = "network";
    installed = [];
    await openSettings();

    expect(within(section()).getByRole("button", { name: "Retry" })).toBeInTheDocument();
  });

  it("leaves focus to Sign in when the player signs out while Retry is busy", async () => {
    terms = "network";
    installed = [];
    await openSettings();
    setupHeld = deferred();
    fireEvent.click(within(section()).getByRole("button", { name: "Retry" }));

    await userEvent.click(screen.getByRole("button", { name: "Account" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sign out" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Sign out" }));

    await vi.waitFor(() => expect(sidebarItem("Sign in")).toHaveFocus());
  });
});

describe("Google Play's terms screen", () => {
  it("says why Accept is off when the terms can't be shown", async () => {
    terms = { state: "required", content: "   " };
    await start();

    const dialog = await screen.findByRole("dialog");

    expect(within(dialog).getByRole("button", { name: "Accept" })).toHaveAccessibleDescription(
      "Couldn't show Google's terms, so they can't be accepted.",
    );
  });
});

describe("Google Play's terms while they are being accepted", () => {
  it("draws Accept off in colours that keep its label readable, not faded", async () => {
    terms = { state: "required", content: "Made-up terms" };
    await start();

    const accept = within(await screen.findByRole("dialog")).getByRole("button", { name: "Accept" });

    expect(accept).toHaveClass("aria-disabled:text-text-muted");
    expect(accept).not.toHaveClass("aria-disabled:opacity-60");
  });
});

describe("Sign out while the account signs out", () => {
  it("is drawn off in a colour that keeps it readable, not faded", async () => {
    invoke.mockImplementation((command: string) => {
      if (command === "google_status") return Promise.resolve(account);
      if (command === "google_sign_out") return new Promise(() => {});
      return Promise.resolve([]);
    });
    render(<Library />);
    await userEvent.click(await screen.findByRole("button", { name: "Account" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sign out" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Sign out" }));
    await userEvent.click(screen.getByRole("button", { name: "Account" }));

    const item = screen.getByRole("menuitem", { name: "Sign out" });

    expect(item).toHaveClass("data-disabled:text-text-muted");
    expect(item).not.toHaveClass("data-disabled:opacity-50");
  });
});

describe("the pane", () => {
  it("opens Settings and another profile's page at the top", async () => {
    await start();
    Object.defineProperty(main(), "scrollTop", { configurable: true, writable: true, value: 300 });

    await userEvent.click(sidebarItem("Settings"));
    expect(main().scrollTop).toBe(0);

    main().scrollTop = 300;
    await userEvent.click(sidebarItem("Creative"));
    expect(main().scrollTop).toBe(0);
  });

  it("shows no cue below when only the padding under the last row is hidden", async () => {
    await openSettings();
    const hidden = (pixels: number) => {
      Object.defineProperty(main(), "clientHeight", { configurable: true, value: 400 });
      Object.defineProperty(main(), "scrollHeight", { configurable: true, value: 400 + pixels });
      fireEvent.scroll(main());
      return !within(main().parentElement!).getByTestId("more-below").className.includes("opacity-0");
    };

    expect(hidden(24)).toBe(false);
    expect(hidden(40)).toBe(true);
  });
});

describe("a download that unpacks", () => {
  it("shows the focus ring on the card that takes focus", async () => {
    installed = [];
    await start();
    const download = await within(screen.getByTestId("profile-pane")).findByRole("button", { name: "Download" });
    await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(download);
    await act(async () => channels.at(-1)!.onmessage({ event: "extracting" }));

    const card = screen.getByTestId("download-card");
    expect(card).toHaveFocus();
    expect(card).toHaveClass("focus-visible:outline-2");
    expect(card).not.toHaveClass("outline-none");
  });
});
