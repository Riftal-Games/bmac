import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ContentTabs as Tabbed } from "./ContentTabs";
import { Library } from "./Library";
import { useDeleteContent } from "./useDeleteContent";
import { useImport } from "./useImport";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative builds", version: "1.21.72.01" },
];

type Worlds = (profileId: string) => Promise<unknown>;
type Icon = (id: string, profileId: string, kind: string) => Promise<unknown>;

function backend({
  list = async () => profiles,
  worlds = async () => [],
  packs = async () => [],
  icon = async () => null,
}: { list?: () => Promise<unknown>; worlds?: Worlds; packs?: Worlds; icon?: Icon } = {}) {
  invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
    if (command === "google_status") return { state: "signed_out" };
    if (command === "profiles_list") return list();
    if (command === "content_worlds") return worlds(String(args?.profileId));
    if (command === "content_packs") return packs(String(args?.profileId));
    if (command === "content_icon") return icon(String(args?.id), String(args?.profileId), String(args?.kind));
    if (command === "versions_installed") return [{ name: "1.21.72.01" }];
    if (command === "versions_remote") return [];
    return [];
  });
}

function ContentTabs({ profileId, playing }: { profileId: string; playing: boolean }) {
  const gameId = playing ? profileId : null;
  const imports = useImport(profileId, gameId);
  const deletions = useDeleteContent(profileId, gameId);
  return <Tabbed profileId={profileId} playing={playing} imports={imports} deletions={deletions} />;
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

  it("say one line per panel, with one Import button and no search field", async () => {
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
    expect(screen.getAllByRole("button", { name: "Import" })).toHaveLength(1);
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
  [within(row).getByRole("rowheader"), within(row).getAllByRole("cell")[0]!].map((cell) => cell.textContent);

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
    expect(screen.getByRole("button", { name: "Import" })).toHaveFocus();
    // Each row's menu button is next, and nothing else in the panel.
    for (const button of within(panel()).getAllByRole("button")) {
      await userEvent.tab();
      expect(button).toHaveFocus();
    }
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

const jpeg = (name: string) => `data:image/jpeg;base64,${btoa(name)}`;
const withIcons = worlds.map((world, index) => ({ ...world, hasIcon: index < 3 }));
const iconCalls = () => invoke.mock.calls.filter(([command]) => command === "content_icon").map(([, args]) => args);
const preview = (name: string) =>
  within(panel()).getByText(name).closest("tr")!.querySelector<HTMLImageElement>("img");
const tile = (name: string) =>
  within(within(panel()).getByText(name).closest("tr")!).getByTestId("world-tile").querySelector("svg");

describe("The world previews", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("ask once for each world with one, and draw it beside the name with an empty alt", async () => {
    backend({ worlds: async () => withIcons, icon: async (id) => jpeg(id) });
    render(<ContentTabs profileId="p1" playing={false} />);
    await within(panel()).findByRole("table");

    await vi.waitFor(() => expect(preview("Skyblock")).not.toBeNull());
    expect(iconCalls()).toEqual(["w-1", "w-2", "w-3"].map((id) => ({ profileId: "p1", kind: "world", id })));
    const image = preview("Home base")!;
    expect(image).toHaveAttribute("src", jpeg("w-1"));
    expect(image).toHaveAttribute("alt", "");
    expect(image.parentElement).toHaveClass("aspect-video");
    expect(within(panel()).getAllByRole("rowheader")[0]).toHaveAccessibleName("Home base");
    expect(preview("Village")).toBeNull();
    expect(tile("Village")).toBeInTheDocument();

    expect(image).toHaveClass("opacity-0");
    fireEvent.load(image);
    expect(image).toHaveClass("opacity-100");
  });

  it("aren't asked for again when the player leaves the Worlds tab and returns", async () => {
    backend({ worlds: async () => withIcons, icon: async (id) => jpeg(id) });
    render(<ContentTabs profileId="p1" playing={false} />);
    await within(panel()).findByRole("table");
    await vi.waitFor(() => expect(preview("Home base")).not.toBeNull());

    await userEvent.click(screen.getByRole("tab", { name: "Add-ons" }));
    await userEvent.click(screen.getByRole("tab", { name: "Worlds" }));

    expect(preview("Home base")).toHaveAttribute("src", jpeg("w-1"));
    expect(iconCalls()).toHaveLength(3);
  });

  it("don't hold the rows back, and leave the tile for a null answer or a failure", async () => {
    const answers = { "w-1": deferred<unknown>(), "w-2": deferred<unknown>(), "w-3": deferred<unknown>() };
    backend({ worlds: async () => withIcons, icon: (id) => answers[id as keyof typeof answers].promise });
    render(<ContentTabs profileId="p1" playing={false} />);

    await within(panel()).findByRole("table");
    expect(bodyRows()).toHaveLength(5);
    expect(panel().querySelector("img")).toBeNull();
    // An answer given before its request is made would be a rejection nothing handles.
    await vi.waitFor(() => expect(iconCalls()).toHaveLength(3));

    await act(async () => {
      answers["w-1"].resolve(null);
      answers["w-2"].reject("unknown_item");
      answers["w-3"].resolve(jpeg("w-3"));
    });

    expect(preview("Skyblock")).not.toBeNull();
    for (const name of ["Home base", "Nether hub"]) {
      expect(preview(name)).toBeNull();
      expect(tile(name)).toBeInTheDocument();
    }
    expect(within(panel()).queryByRole("alert")).toBeNull();
  });

  it("give way to the tile when the image fails to decode", async () => {
    backend({ worlds: async () => withIcons, icon: async (id) => jpeg(id) });
    render(<ContentTabs profileId="p1" playing={false} />);
    await within(panel()).findByRole("table");
    await vi.waitFor(() => expect(preview("Skyblock")).not.toBeNull());

    fireEvent.error(preview("Home base")!);

    expect(preview("Home base")).toBeNull();
    expect(tile("Home base")).toBeInTheDocument();
    expect(preview("Skyblock")).not.toBeNull();
  });

  it("drop what the last profile's requests return late, even for a world with the same id", async () => {
    const late = deferred<unknown>();
    const own = deferred<unknown>();
    backend({
      worlds: async () => withIcons.slice(0, 1),
      icon: (_, profileId) => (profileId === "p1" ? late.promise : own.promise),
    });
    const { rerender } = render(<ContentTabs profileId="p1" playing={false} />);
    await within(panel()).findByRole("table");

    rerender(<ContentTabs profileId="p2" playing={false} />);
    await within(panel()).findByRole("table");
    await act(async () => late.resolve(jpeg("old")));
    expect(preview("Home base")).toBeNull();

    await act(async () => own.resolve(jpeg("new")));
    expect(preview("Home base")).toHaveAttribute("src", jpeg("new"));
  });

  it("never show the last profile's image on another's world with the same id", async () => {
    backend({
      worlds: async () => withIcons.slice(0, 1),
      icon: (_, profileId) => (profileId === "p1" ? Promise.resolve(jpeg("old")) : new Promise(() => {})),
    });
    const { rerender } = render(<ContentTabs profileId="p1" playing={false} />);
    await within(panel()).findByRole("table");
    await vi.waitFor(() => expect(preview("Home base")).not.toBeNull());

    rerender(<ContentTabs profileId="p2" playing={false} />);
    await within(panel()).findByRole("table");

    expect(preview("Home base")).toBeNull();
  });

  it("are asked for again when the profile's game ends, staying until the new ones come", async () => {
    const later = { "w-1": deferred<unknown>(), "w-2": deferred<unknown>() };
    let lists = 0;
    backend({
      worlds: async () => (++lists === 1 ? withIcons : withIcons.map((w) => ({ ...w, hasIcon: w.id < "w-3" }))),
      icon: (id) => (lists === 1 ? Promise.resolve(jpeg(id)) : later[id as keyof typeof later].promise),
    });
    const { rerender } = render(<ContentTabs profileId="p1" playing />);
    await within(panel()).findByRole("table");
    await vi.waitFor(() => expect(preview("Skyblock")).not.toBeNull());

    rerender(<ContentTabs profileId="p1" playing={false} />);
    await vi.waitFor(() => expect(iconCalls()).toHaveLength(5));

    expect(preview("Home base")).toHaveAttribute("src", jpeg("w-1"));
    expect(preview("Skyblock")).toBeNull();

    await act(async () => {
      later["w-1"].resolve(jpeg("saved again"));
      later["w-2"].reject("disk");
    });
    expect(preview("Home base")).toHaveAttribute("src", jpeg("saved again"));
    expect(preview("Nether hub")).toBeNull();
  });
});

const pack = (kind: string, id: string, name: string, version: string | null = "1.0.0", hasIcon = false) => ({
  kind,
  id,
  name,
  version,
  hasIcon,
});
const packs = [
  pack("behavior_pack", "backpacks", "Backpacks", "2.1.0", true),
  pack("resource_pack", "faithful", "Faithful", "1.19.0", true),
  pack("behavior_pack", "kit", "Furniture kit", null),
  pack("resource_pack", "kit", "Furniture kit art", "0.3.0"),
  // The same folder name as a behaviour pack's, which the backend allows.
  pack("resource_pack", "backpacks", "Backpacks art", null, true),
];
const packCalls = () => invoke.mock.calls.filter(([command]) => command === "content_packs");
const open = (name: string) => userEvent.click(screen.getByRole("tab", { name }));
const items = () => within(panel()).getAllByRole("listitem");
const texts = () => items().map((item) => [...item.querySelectorAll(":scope > span[title]")].map((n) => n.textContent));
const picture = (name: string) => within(panel()).getByText(name).closest("li")!.querySelector("img");

describe("The pack panels", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("list their own kind in the order given, with tile, name and version when known", async () => {
    backend({ packs: async () => packs });
    render(<ContentTabs profileId="p1" playing={false} />);

    await open("Add-ons");
    await within(panel()).findByRole("list");
    expect(texts()).toEqual([["Backpacks", "2.1.0"], ["Furniture kit"]]);
    expect(within(items()[1]!).getByTestId("pack-tile").querySelector("svg")).toBeInTheDocument();
    expect(panel()).toHaveAttribute("tabindex", "-1");
    expect(within(panel()).queryByRole("switch")).toBeNull();

    await open("Resource packs");
    expect(texts()).toEqual([["Faithful", "1.19.0"], ["Furniture kit art", "0.3.0"], ["Backpacks art"]]);
    expect(packCalls()).toEqual([["content_packs", { profileId: "p1" }]]);
  });

  it("draw each pack's icon by its kind and id, keeping the tile when there is none or it fails", async () => {
    backend({
      packs: async () => packs,
      icon: (id, _, kind) =>
        id === "faithful" ? Promise.reject("disk") : Promise.resolve(jpeg(`${kind} ${id}`)),
    });
    render(<ContentTabs profileId="p1" playing={false} />);

    await open("Add-ons");
    await vi.waitFor(() => expect(picture("Backpacks")).toHaveAttribute("src", jpeg("behavior_pack backpacks")));
    expect(picture("Furniture kit")).toBeNull();

    await open("Resource packs");
    expect(picture("Backpacks art")).toHaveAttribute("src", jpeg("resource_pack backpacks"));
    expect(picture("Faithful")).toBeNull();
    expect(iconCalls()).toHaveLength(3);
  });

  it("say their empty line when the profile has only the other kind", async () => {
    backend({ packs: async () => packs.filter(({ kind }) => kind === "resource_pack") });
    render(<ContentTabs profileId="p1" playing={false} />);

    await open("Add-ons");
    expect(await within(panel()).findByText("No add-ons yet")).toBeVisible();
    expect(within(panel()).queryByRole("list")).toBeNull();
    expect(panel()).toHaveAttribute("tabindex", "0");
  });

  it.each([
    ["Add-ons", "Loading add-ons", "Couldn't load add-ons", "Backpacks"],
    ["Resource packs", "Loading resource packs", "Couldn't load resource packs", "Faithful"],
  ])("show %s loading, then failed, and load both pack tabs again on Retry", async (tab, loading, failed, name) => {
    const first = deferred<unknown>();
    const second = deferred<unknown>();
    let calls = 0;
    backend({ packs: () => (++calls === 1 ? first.promise : second.promise) });
    render(<ContentTabs profileId="p1" playing={false} />);

    await open(tab);
    expect(within(panel()).getByRole("status", { name: loading })).toBeInTheDocument();

    await act(async () => first.reject("disk"));
    const alert = within(panel()).getByRole("alert");
    expect(alert.textContent).toBe(`${failed}Retry`);

    await userEvent.click(within(alert).getByRole("button", { name: "Retry" }));
    expect(within(panel()).getByRole("status", { name: loading })).toBeInTheDocument();
    expect(panel()).toHaveFocus();

    await act(async () => second.resolve(packs));
    expect(within(panel()).getByText(name)).toBeVisible();
    expect(packCalls()).toHaveLength(2);
    expect(worldCalls()).toHaveLength(1);
  });

  it("don't take the Worlds list down when packs can't load", async () => {
    backend({ worlds: async () => worlds, packs: () => Promise.reject("disk") });
    render(<ContentTabs profileId="p1" playing={false} />);

    expect(await within(panel()).findByRole("table")).toBeVisible();
    expect(within(panel()).queryByRole("alert")).toBeNull();
  });

  it("load again when the game ends, keeping the list until the new one comes", async () => {
    const later = deferred<unknown>();
    let calls = 0;
    backend({ packs: () => (++calls === 1 ? Promise.resolve(packs.slice(0, 1)) : later.promise) });
    const { rerender } = render(<ContentTabs profileId="p1" playing />);
    await open("Add-ons");
    await within(panel()).findByRole("list");

    rerender(<ContentTabs profileId="p1" playing={false} />);
    expect(packCalls()).toHaveLength(2);
    expect(texts()).toEqual([["Backpacks", "2.1.0"]]);

    await act(async () => later.resolve(packs));
    expect(items()).toHaveLength(2);
  });

  it("never show the last profile's packs while another's load, nor its late answer", async () => {
    const first = deferred<unknown>();
    const second = deferred<unknown>();
    backend({ packs: (id) => (id === "p1" ? first.promise : second.promise) });
    const { rerender } = render(<ContentTabs profileId="p1" playing={false} />);
    await open("Add-ons");

    rerender(<ContentTabs profileId="p2" playing={false} />);
    await act(async () => first.resolve(packs));

    expect(within(panel()).getByRole("status", { name: "Loading add-ons" })).toBeInTheDocument();
    expect(within(panel()).queryByText("Backpacks")).toBeNull();
  });
});
