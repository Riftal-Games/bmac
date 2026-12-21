import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ContentTabs } from "./ContentTabs";
import { Library } from "./Library";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative builds", version: "1.21.72.01" },
];

type Worlds = (profileId: string) => Promise<unknown>;

function backend({
  list = async () => profiles,
  worlds = async () => [],
}: { list?: () => Promise<unknown>; worlds?: Worlds } = {}) {
  invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
    if (command === "google_status") return { state: "signed_out" };
    if (command === "profiles_list") return list();
    if (command === "content_worlds") return worlds(String(args?.profileId));
    if (command === "versions_installed") return [{ name: "1.21.72.01" }];
    if (command === "versions_remote") return [];
    return [];
  });
}

const main = () => screen.getByRole("main");
const tabNames = () => screen.getAllByRole("tab").map((tab) => tab.textContent);
const panel = () => screen.getByRole("tabpanel");

describe("The profile's content tabs", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
  });

  it("sit under the profile header, with Worlds selected at start", async () => {
    backend();
    render(<Library />);

    const list = await within(main()).findByRole("tablist", { name: "Profile content" });
    const heading = screen.getByRole("heading", { level: 1, name: "Survival" });
    expect(heading.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(tabNames()).toEqual(["Worlds", "Add-ons", "Resource packs"]);
    expect(screen.getByRole("tab", { name: "Worlds" })).toHaveAttribute("aria-selected", "true");
    expect(panel()).toHaveAccessibleName("Worlds");
  });

  it("move between tabs with the arrow keys, wrapping at the ends", async () => {
    backend();
    render(<ContentTabs profileId="p1" playing={false} />);
    await screen.findByText("No worlds yet");
    screen.getByRole("tab", { name: "Worlds" }).focus();

    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Add-ons" })).toHaveFocus();
    expect(screen.getByRole("tab", { name: "Add-ons" })).toHaveAttribute("aria-selected", "true");
    expect(panel()).toHaveTextContent(/^No add-ons yet$/);

    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Resource packs" })).toHaveAttribute("aria-selected", "true");

    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Worlds" })).toHaveFocus();

    await userEvent.keyboard("{ArrowLeft}");
    expect(screen.getByRole("tab", { name: "Resource packs" })).toHaveFocus();
    expect(screen.getByRole("tab", { name: "Worlds" })).toHaveAttribute("aria-selected", "false");
  });

  it("say one line per panel, with no Import button and no search field", async () => {
    backend();
    render(<ContentTabs profileId="p1" playing={false} />);
    await screen.findByText("No worlds yet");
    const lines: string[] = [];
    for (const name of ["Worlds", "Add-ons", "Resource packs"]) {
      await userEvent.click(screen.getByRole("tab", { name }));
      expect(screen.getAllByRole("tabpanel")).toHaveLength(1);
      lines.push(panel().textContent ?? "");
      expect(within(panel()).queryAllByRole("button")).toEqual([]);
    }

    expect(lines).toEqual(["No worlds yet", "No add-ons yet", "No resource packs yet"]);
    expect(screen.queryByRole("button", { name: /import/i })).toBeNull();
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.queryByRole("searchbox")).toBeNull();
  });

  it("keep the chosen tab when another profile is selected", async () => {
    backend();
    render(<Library />);
    await userEvent.click(await within(main()).findByRole("tab", { name: "Resource packs" }));

    await userEvent.click(screen.getByRole("button", { name: "Creative builds" }));

    expect(await screen.findByRole("heading", { level: 1, name: "Creative builds" })).toBeVisible();
    expect(screen.getByRole("tab", { name: "Resource packs" })).toHaveAttribute("aria-selected", "true");
    expect(panel()).toHaveTextContent("No resource packs yet");
  });

  it("don't show while the profiles load or when they can't load", async () => {
    let fail: (reason: unknown) => void = () => {};
    backend({ list: () => new Promise((_, reject) => (fail = reject)) });
    render(<Library />);

    expect(within(main()).getByRole("status", { name: "Loading profile" })).toBeInTheDocument();
    expect(screen.queryByRole("tablist")).toBeNull();

    fail("disk");

    expect(await screen.findByRole("alert")).toHaveTextContent("Couldn't load profiles");
    expect(screen.queryByRole("tablist")).toBeNull();
    expect(screen.queryByText("No worlds yet")).toBeNull();
  });
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

// Local times, so the tests hold in any time zone.
const at = (year: number, month: number, day: number, hour = 12) =>
  Math.floor(new Date(year, month, day, hour).getTime() / 1000);

const worlds = [
  { id: "w-1", name: "Home base", lastPlayed: at(2026, 11, 21, 8), hasIcon: true },
  { id: "w-2", name: "Nether hub", lastPlayed: at(2026, 11, 20, 23), hasIcon: false },
  { id: "w-3", name: "Skyblock", lastPlayed: at(2026, 11, 12), hasIcon: false },
  { id: "w-4", name: "Village", lastPlayed: at(2025, 9, 21), hasIcon: false },
  { id: "w-5", name: "Never saved", lastPlayed: null, hasIcon: false },
];

const worldCalls = () => invoke.mock.calls.filter(([command]) => command === "content_worlds");
const bodyRows = () => within(panel()).getAllByRole("row").slice(1);
const rowText = (row: HTMLElement) =>
  [within(row).getByRole("rowheader"), within(row).getByRole("cell")].map((cell) => cell.textContent);

describe("The Worlds panel", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2026, 11, 21, 9, 30));
    vi.spyOn(navigator, "language", "get").mockReturnValue("en-GB");
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("lists one row per world in the order given, with its tile, name and when it was last played", async () => {
    backend({ worlds: async () => worlds });
    render(<ContentTabs profileId="p1" playing={false} />);

    const table = await within(panel()).findByRole("table");
    expect(within(table).getAllByRole("columnheader").map((head) => head.textContent)).toEqual([
      "World",
      "Last played",
    ]);
    expect(bodyRows().map(rowText)).toEqual([
      ["Home base", "Today"],
      ["Nether hub", "Yesterday"],
      ["Skyblock", "12 Dec"],
      ["Village", "21 Oct 2025"],
      ["Never saved", ""],
    ]);
    expect(within(bodyRows()[0]!).getByTestId("world-tile")).toBeInTheDocument();
    expect(worldCalls()).toEqual([["content_worlds", { profileId: "p1" }]]);
    expect(panel().textContent).not.toMatch(/\/|Users|\.mcworld/);
  });

  it("writes the date in the player's locale", async () => {
    vi.spyOn(navigator, "language", "get").mockReturnValue("en-US");
    backend({ worlds: async () => worlds.slice(2, 4) });
    render(<ContentTabs profileId="p1" playing={false} />);

    await within(panel()).findByRole("table");
    expect(bodyRows().map(rowText)).toEqual([
      ["Skyblock", "Dec 12"],
      ["Village", "Oct 21, 2025"],
    ]);
  });

  it("says No worlds yet for a profile with none", async () => {
    backend({ worlds: async () => [] });
    render(<ContentTabs profileId="p1" playing={false} />);

    expect(await within(panel()).findByText("No worlds yet")).toBeVisible();
    expect(within(panel()).queryByRole("table")).toBeNull();
  });

  it("shows an outline while the worlds load", async () => {
    const answer = deferred<unknown>();
    backend({ worlds: () => answer.promise });
    render(<ContentTabs profileId="p1" playing={false} />);

    expect(within(panel()).getByRole("status", { name: "Loading worlds" })).toBeInTheDocument();
    expect(within(panel()).queryByText("No worlds yet")).toBeNull();

    answer.resolve(worlds.slice(0, 1));

    expect(await within(panel()).findByRole("table")).toBeVisible();
    expect(within(panel()).queryByRole("status")).toBeNull();
  });

  it("says Couldn't load worlds with Retry when the list fails, and loads again from an outline on Retry", async () => {
    const second = deferred<unknown>();
    let calls = 0;
    backend({ worlds: () => (++calls === 1 ? Promise.reject("disk") : second.promise) });
    render(<ContentTabs profileId="p1" playing={false} />);

    const alert = await within(panel()).findByRole("alert");
    expect(alert).toHaveTextContent(/^Couldn't load worlds\s*Retry$/);
    expect(within(panel()).queryByText("No worlds yet")).toBeNull();

    await userEvent.click(within(alert).getByRole("button", { name: "Retry" }));

    expect(within(panel()).getByRole("status", { name: "Loading worlds" })).toBeInTheDocument();
    expect(within(panel()).queryByRole("alert")).toBeNull();
    expect(panel()).toHaveFocus();

    second.resolve(worlds.slice(0, 2));

    expect(await within(panel()).findByRole("table")).toBeVisible();
    expect(bodyRows()).toHaveLength(2);
    expect(worldCalls()).toHaveLength(2);
  });

  it("never shows the backend's text when the list fails", async () => {
    backend({ worlds: () => Promise.reject("failed to read /Users/someone/worlds") });
    render(<ContentTabs profileId="p1" playing={false} />);

    expect(await within(panel()).findByRole("alert")).toHaveTextContent("Couldn't load worlds");
    expect(panel().textContent).not.toContain("someone");
  });

  it("loads the newly selected profile's worlds from an outline, dropping a late answer for the last one", async () => {
    const first = deferred<unknown>();
    const second = deferred<unknown>();
    backend({ worlds: (id) => (id === "p1" ? first.promise : second.promise) });
    const { rerender } = render(<ContentTabs profileId="p1" playing={false} />);

    rerender(<ContentTabs profileId="p2" playing={false} />);
    second.resolve([worlds[3]]);
    await within(panel()).findByRole("table");
    expect(bodyRows().map(rowText)).toEqual([["Village", "21 Oct 2025"]]);

    await act(async () => first.resolve(worlds.slice(0, 1)));

    expect(bodyRows().map(rowText)).toEqual([["Village", "21 Oct 2025"]]);
    expect(within(panel()).queryByText("Home base")).toBeNull();
    expect(worldCalls().map(([, args]) => args)).toEqual([{ profileId: "p1" }, { profileId: "p2" }]);
  });

  it("shows the outline, not the last profile's worlds, while another profile's load", async () => {
    const second = deferred<unknown>();
    backend({ worlds: (id) => (id === "p1" ? Promise.resolve(worlds) : second.promise) });
    const { rerender } = render(<ContentTabs profileId="p1" playing={false} />);
    await within(panel()).findByRole("table");

    rerender(<ContentTabs profileId="p2" playing={false} />);

    expect(within(panel()).getByRole("status", { name: "Loading worlds" })).toBeInTheDocument();
    expect(within(panel()).queryByText("Home base")).toBeNull();
  });

  it("loads again when the profile's game ends, keeping the list until the new one comes", async () => {
    const later = deferred<unknown>();
    let calls = 0;
    backend({ worlds: () => (++calls === 1 ? Promise.resolve(worlds.slice(1, 2)) : later.promise) });
    const { rerender } = render(<ContentTabs profileId="p1" playing={false} />);
    await within(panel()).findByRole("table");

    rerender(<ContentTabs profileId="p1" playing />);
    expect(worldCalls()).toHaveLength(1);

    rerender(<ContentTabs profileId="p1" playing={false} />);
    expect(worldCalls()).toHaveLength(2);
    expect(within(panel()).queryByRole("status")).toBeNull();
    expect(bodyRows().map(rowText)).toEqual([["Nether hub", "Yesterday"]]);

    later.resolve(worlds.slice(0, 2));

    await vi.waitFor(() => expect(bodyRows()).toHaveLength(2));
    expect(bodyRows().map(rowText)[0]).toEqual(["Home base", "Today"]);
  });

  it("loads once when the selection moves off a profile whose game runs", async () => {
    backend({ worlds: async () => [] });
    const { rerender } = render(<ContentTabs profileId="p1" playing />);
    await within(panel()).findByText("No worlds yet");

    rerender(<ContentTabs profileId="p2" playing={false} />);
    await within(panel()).findByText("No worlds yet");

    expect(worldCalls().map(([, args]) => args)).toEqual([{ profileId: "p1" }, { profileId: "p2" }]);
  });

  it("is not a tab stop once it holds rows, and the arrow keys still move between tabs", async () => {
    backend({ worlds: async () => worlds });
    render(
      <>
        <ContentTabs profileId="p1" playing={false} />
        <button type="button">After</button>
      </>,
    );
    await within(panel()).findByRole("table");
    expect(panel()).toHaveAttribute("tabindex", "-1");

    screen.getByRole("tab", { name: "Worlds" }).focus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "After" })).toHaveFocus();

    screen.getByRole("tab", { name: "Worlds" }).focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Add-ons" })).toHaveFocus();
    expect(panel()).toHaveTextContent("No add-ons yet");
    await userEvent.keyboard("{ArrowLeft}");
    expect(screen.getByRole("tab", { name: "Worlds" })).toHaveFocus();
    expect(within(panel()).getByRole("table")).toBeVisible();
  });

  it("follows the profile selected in the library", async () => {
    backend({ worlds: async (id) => (id === "p1" ? worlds.slice(0, 1) : worlds.slice(2, 3)) });
    render(<Library />);

    await within(main()).findByRole("table");
    expect(bodyRows().map(rowText)).toEqual([["Home base", "Today"]]);

    await userEvent.click(screen.getByRole("button", { name: "Creative builds" }));

    expect(await within(panel()).findByText("Skyblock")).toBeVisible();
    expect(within(panel()).queryByText("Home base")).toBeNull();
  });
});
