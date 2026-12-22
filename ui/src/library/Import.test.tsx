import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ContentTabs } from "./ContentTabs";
import { Library } from "./Library";
import { useDeleteContent } from "./useDeleteContent";
import { useImport } from "./useImport";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative builds", version: "1.21.72.01" },
];
const world = { id: "w-1", name: "Home base", lastPlayed: null, hasIcon: false };
const resources = { kind: "resource_pack", id: "faithful", name: "Faithful", version: null, hasIcon: false };
const behaviour = { kind: "behavior_pack", id: "backpacks", name: "Backpacks", version: null, hasIcon: false };

type Import = (profileId: string) => Promise<unknown>;

// The lists hold nothing until an import has settled, as for a new profile.
function backend({
  imports,
  check = { state: "ready" },
  reload,
}: {
  imports: Import;
  check?: object;
  /** Holds back the worlds asked for after an import. */
  reload?: Promise<unknown>;
}) {
  let imported = false;
  let listed = profiles;
  invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
    if (command === "content_import") {
      return imports(String(args?.profileId)).finally(() => (imported = true));
    }
    if (command === "content_worlds") {
      if (!imported) return [world];
      await reload;
      return [world, { ...world, id: "w-2", name: "Imported world" }];
    }
    if (command === "content_packs") return imported ? [resources, behaviour] : [];
    if (command === "profiles_list") return listed;
    if (command === "profiles_delete") {
      listed = listed.filter(({ id }) => id !== args?.id);
      return null;
    }
    if (command === "google_status") return { state: "signed_out" };
    if (command === "versions_installed") return [{ name: "1.21.72.01" }];
    if (command === "game_check") return check;
    return [];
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

function Tabs({ profileId = "p1", playingId = null }: { profileId?: string; playingId?: string | null }) {
  const imports = useImport(profileId, playingId);
  const deletions = useDeleteContent(profileId, playingId);
  return (
    <ContentTabs profileId={profileId} playing={playingId === profileId} imports={imports} deletions={deletions} />
  );
}

const button = () => screen.getByRole("button", { name: "Import" });
const press = () => userEvent.click(button());
const tab = (name: string) => screen.getByRole("tab", { name });
const selectedTab = () => screen.getByRole("tab", { selected: true }).textContent;
const panel = () => screen.getByRole("tabpanel");
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);
const select = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const line = () => screen.queryByRole("alert")?.textContent ?? null;
const added = (...items: { kind?: string; id: string; name: string }[]) => ({
  added: items.map(({ kind = "world", id, name }) => ({ kind, id, name })),
  failures: [],
});

describe("Import", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
  });

  it("is one button after the tabs, outside the tab list, the same on every tab", async () => {
    backend({ imports: async () => null });
    render(<Tabs />);
    const first = button();

    expect(screen.getByRole("tablist")).not.toContainElement(first);
    expect(screen.getByRole("tablist").nextElementSibling).toBe(first);
    for (const name of ["Add-ons", "Resource packs"]) {
      await userEvent.click(tab(name));
      expect(button()).toBe(first);
    }
  });

  it("is busy and off, but focusable, until the call settles, and calls once", async () => {
    const answer = deferred<unknown>();
    backend({ imports: () => answer.promise });
    render(<Tabs />);

    await press();
    await press();
    await userEvent.click(tab("Add-ons"));
    await press();

    expect(calls("content_import")).toEqual([["content_import", { profileId: "p1" }]]);
    expect(button()).toHaveAttribute("aria-busy", "true");
    expect(button()).toHaveAttribute("aria-disabled", "true");
    expect(button()).not.toBeDisabled();
    expect(button()).toHaveFocus();
    expect(button().querySelector(".animate-spin")).not.toBeNull();

    await act(async () => answer.resolve(null));

    expect(button()).not.toHaveAttribute("aria-busy");
    expect(button()).not.toHaveAttribute("aria-disabled");
    expect(button().querySelector(".animate-spin")).toBeNull();
  });

  it.each([
    ["a world", [world], "Worlds", "Home base"],
    ["a resource pack", [resources], "Resource packs", "Faithful"],
    ["a behaviour pack", [behaviour], "Add-ons", "Backpacks"],
    ["an add-on whose resource pack comes first", [resources, behaviour], "Add-ons", "Backpacks"],
    ["a resource pack before a world", [resources, world], "Resource packs", "Faithful"],
  ])("reloads the lists and switches the tab for %s", async (_, items, name, shown) => {
    backend({ imports: async () => added(...items) });
    render(<Tabs />);
    // Starts on a tab other than the one expected.
    await userEvent.click(tab(name === "Worlds" ? "Add-ons" : "Worlds"));

    await press();

    expect(await within(panel()).findByText(shown)).toBeVisible();
    expect(selectedTab()).toBe(name);
    expect(calls("content_worlds")).toHaveLength(2);
    expect(calls("content_packs")).toHaveLength(2);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("changes nothing on a cancel", async () => {
    backend({ imports: async () => null });
    render(<Tabs />);
    await userEvent.click(tab("Resource packs"));

    await press();

    expect(selectedTab()).toBe("Resource packs");
    expect(calls("content_worlds")).toHaveLength(1);
    expect(calls("content_packs")).toHaveLength(1);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it.each([
    ["not_content", "That file isn't a world or pack"],
    ["unsupported_content", "Only worlds, add-ons and resource packs can be imported"],
    ["too_large", "That file is too large"],
    ["no_space", "Not enough disk space"],
    ["playing", "Stop the game to import"],
    ["disk", "Couldn't import that file"],
    ["internal", "Couldn't import that file"],
  ])("says the line for a %s failure, and for a call rejected with it", async (kind, line) => {
    let calls = 0;
    backend({
      imports: () =>
        ++calls === 1 ? Promise.resolve({ added: [], failures: [kind, "too_large"] }) : Promise.reject(kind),
    });
    render(<Tabs />);

    await press();
    const first = await screen.findByRole("alert");
    expect(first.textContent).toBe(line);
    expect(button()).toHaveAccessibleDescription(line);

    await press();
    await vi.waitFor(() => expect(screen.getByRole("alert")).not.toBe(first));
    expect(screen.getByRole("alert").textContent).toBe(line);
    expect(button()).not.toHaveAttribute("aria-disabled");
  });

  it("still shows what was added when another file failed", async () => {
    backend({ imports: async () => ({ ...added(behaviour), failures: ["not_content"] }) });
    render(<Tabs />);

    await press();

    expect(await within(panel()).findByText("Backpacks")).toBeVisible();
    expect(selectedTab()).toBe("Add-ons");
    expect(screen.getByRole("alert")).toHaveTextContent("That file isn't a world or pack");
  });

  it("drops the line when the next import starts", async () => {
    const next = deferred<unknown>();
    let calls = 0;
    backend({ imports: () => (++calls === 1 ? Promise.reject("disk") : next.promise) });
    render(<Tabs />);
    await press();
    await screen.findByRole("alert");

    await press();

    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("opens no panel while the game runs, says why, and drops that line when the game ends", async () => {
    backend({ imports: async () => null });
    const { rerender } = render(<Tabs playingId="p1" />);
    expect(button()).toHaveAttribute("aria-disabled", "true");
    expect(button()).not.toHaveAttribute("aria-busy");
    expect(screen.queryByRole("alert")).toBeNull();

    await press();

    expect(screen.getByRole("alert")).toHaveTextContent("Stop the game to import");
    expect(button()).toHaveFocus();
    expect(calls("content_import")).toHaveLength(0);

    rerender(<Tabs />);

    expect(screen.queryByRole("alert")).toBeNull();
    expect(button()).not.toHaveAttribute("aria-disabled");
  });

  it("is off in the library while the selected profile's game runs, and on for another profile", async () => {
    backend({ imports: async () => null, check: { state: "playing", profileId: "p1" } });
    render(<Library />);
    await screen.findByRole("tablist");
    await vi.waitFor(() => expect(button()).toHaveAttribute("aria-disabled", "true"));

    await press();
    expect(screen.getByText("Stop the game to import")).toBeVisible();
    expect(calls("content_import")).toHaveLength(0);

    await userEvent.click(screen.getByRole("button", { name: "Creative builds" }));
    expect(button()).not.toHaveAttribute("aria-disabled");
    expect(screen.queryByText("Stop the game to import")).toBeNull();

    await press();
    expect(calls("content_import")).toEqual([["content_import", { profileId: "p2" }]]);
    expect(screen.queryByText("Stop the game to import")).toBeNull();
  });

  it("stays off across profiles and Settings while a call runs", async () => {
    const answer = deferred<unknown>();
    backend({ imports: () => answer.promise });
    render(<Library />);
    await screen.findByRole("tablist");
    await press();

    await userEvent.click(screen.getByRole("button", { name: "Creative builds" }));
    expect(button()).toHaveAttribute("aria-busy", "true");
    await press();

    await userEvent.click(screen.getByRole("button", { name: "Settings" }));
    await userEvent.click(screen.getByRole("button", { name: "Survival" }));
    expect(button()).toHaveAttribute("aria-busy", "true");
    await press();

    expect(calls("content_import")).toHaveLength(1);
    await act(async () => answer.resolve(null));
    expect(button()).not.toHaveAttribute("aria-busy");
  });

  it.each([
    ["an answer", (answer: ReturnType<typeof deferred<unknown>>) =>
      answer.resolve({ ...added(behaviour), failures: ["no_space"] })],
    ["a rejection", (answer: ReturnType<typeof deferred<unknown>>) => answer.reject("no_space")],
  ])("keeps the line from %s for its profile, which wasn't selected when it came", async (_, settle) => {
    const answer = deferred<unknown>();
    backend({ imports: () => answer.promise });
    render(<Library />);
    await screen.findByRole("tablist");
    await press();
    await select("Creative builds");

    await act(async () => settle(answer));

    expect(selectedTab()).toBe("Worlds");
    expect(line()).toBeNull();
    expect(button()).not.toHaveAttribute("aria-busy");
    await select("Survival");
    expect(line()).toBe("Not enough disk space");
    expect(selectedTab()).toBe("Worlds");
  });

  it("takes an answer for a profile selected again before it came, and shows its line only there", async () => {
    const answer = deferred<unknown>();
    backend({ imports: () => answer.promise });
    render(<Library />);
    await screen.findByRole("tablist");
    await press();
    await select("Creative builds");
    await select("Survival");

    await act(async () => answer.resolve({ ...added(behaviour), failures: ["no_space"] }));

    expect(await within(panel()).findByText("Backpacks")).toBeVisible();
    expect(selectedTab()).toBe("Add-ons");
    expect(line()).toBe("Not enough disk space");

    await select("Creative builds");
    expect(line()).toBeNull();
    await select("Survival");
    expect(line()).toBe("Not enough disk space");
  });

  it("drops a profile's line on its own next import, not on another profile's", async () => {
    const kinds = ["no_space", "too_large"];
    backend({ imports: () => Promise.reject(kinds.shift() ?? "disk") });
    const { rerender } = render(<Tabs />);
    await press();
    await screen.findByRole("alert");

    rerender(<Tabs profileId="p2" />);
    expect(line()).toBeNull();
    await press();
    await vi.waitFor(() => expect(line()).toBe("That file is too large"));

    rerender(<Tabs />);
    expect(line()).toBe("Not enough disk space");
    await press();
    await vi.waitFor(() => expect(line()).toBe("Couldn't import that file"));
    rerender(<Tabs profileId="p2" />);
    expect(line()).toBe("That file is too large");
  });

  it("leaves nothing behind for a profile deleted while its import ran", async () => {
    const answer = deferred<unknown>();
    backend({ imports: () => answer.promise });
    render(<Library />);
    await screen.findByRole("tablist");
    await press();
    await userEvent.click(screen.getByRole("button", { name: "Profile options" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Delete" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Delete" }));
    await screen.findByRole("heading", { level: 1, name: "Creative builds" });

    await act(async () => answer.resolve({ ...added(behaviour), failures: ["no_space"] }));

    expect(line()).toBeNull();
    expect(selectedTab()).toBe("Worlds");
    expect(button()).not.toHaveAttribute("aria-busy");
  });

  it("announces the line again when Import is pressed again while the game runs", async () => {
    backend({ imports: async () => null });
    render(<Tabs playingId="p1" />);
    await press();
    const first = screen.getByRole("alert");

    await press();

    expect(screen.getByRole("alert")).not.toBe(first);
    expect(line()).toBe("Stop the game to import");
  });

  it.each([
    ["every file failed", () => Promise.resolve({ added: [], failures: ["not_content"] })],
    ["the call is rejected", () => Promise.reject("disk")],
  ])("reloads the lists when %s", async (_, imports) => {
    backend({ imports });
    render(<Tabs />);
    await within(panel()).findByRole("table");

    await press();

    expect(await within(panel()).findByText("Imported world")).toBeVisible();
    expect(calls("content_worlds")).toHaveLength(2);
    expect(calls("content_packs")).toHaveLength(2);
  });

  it("keeps the list on screen while it reloads", async () => {
    const reload = deferred<unknown>();
    backend({ imports: async () => added(world), reload: reload.promise });
    render(<Tabs />);
    await within(panel()).findByRole("table");

    await press();
    await vi.waitFor(() => expect(calls("content_worlds")).toHaveLength(2));

    expect(within(panel()).getByText("Home base")).toBeVisible();
    expect(within(panel()).queryByRole("status")).toBeNull();

    await act(async () => reload.resolve(undefined));
    expect(within(panel()).getByText("Imported world")).toBeVisible();
  });

  it("keeps a playing line when the game starts, and drops it when that profile's game ends", async () => {
    backend({ imports: () => Promise.reject("playing") });
    const { rerender } = render(<Tabs />);
    await press();
    await screen.findByRole("alert");

    rerender(<Tabs playingId="p1" />);
    expect(line()).toBe("Stop the game to import");

    // The game ends while another profile is selected.
    rerender(<Tabs profileId="p2" playingId="p1" />);
    rerender(<Tabs profileId="p2" />);
    rerender(<Tabs />);
    expect(line()).toBeNull();
  });

  it("keeps a playing line when another profile's game ends", async () => {
    backend({ imports: () => Promise.reject("playing") });
    const { rerender } = render(<Tabs />);
    await press();
    await screen.findByRole("alert");

    rerender(<Tabs playingId="p2" />);
    rerender(<Tabs />);

    expect(line()).toBe("Stop the game to import");
  });

  it("keeps any other line when the game ends", async () => {
    backend({ imports: () => Promise.reject("disk") });
    const { rerender } = render(<Tabs />);
    await press();
    await screen.findByRole("alert");

    rerender(<Tabs playingId="p1" />);
    rerender(<Tabs />);

    expect(line()).toBe("Couldn't import that file");
  });
});
