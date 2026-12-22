import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { StrictMode } from "react";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Library } from "./Library";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
  Channel: class {
    onmessage: (message: unknown) => void = () => {};
  },
}));

type Emit = (event: unknown) => void;
/** The registered listeners, as Tauri would hold them. */
const listeners = new Set<Emit>();
let listen: (emit: Emit) => Promise<() => void>;
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ onDragDropEvent: (emit: Emit) => listen(emit) }),
}));

const register = (emit: Emit) => {
  listeners.add(emit);
  return Promise.resolve(() => void listeners.delete(emit));
};

const FILE = "/Users/someone/Downloads/Secret world.mcworld";
const send = (type: "enter" | "over" | "leave" | "drop", paths: string[] = [FILE]) =>
  act(async () => {
    for (const emit of [...listeners]) emit({ payload: { type, paths, position: { x: 1, y: 1 } } });
  });

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative builds", version: "1.21.72.01" },
];
const world = { id: "w-1", name: "Home base", lastPlayed: null, hasIcon: false };
const imported = { id: "w-2", name: "Imported world", lastPlayed: null, hasIcon: false };
const pack = { kind: "behavior_pack", id: "backpacks", name: "Backpacks", version: null, hasIcon: false };
const addedPack = { added: [{ kind: "behavior_pack", id: "backpacks", name: "Backpacks" }], failures: [] };

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

function backend({
  dropped = async () => null as unknown,
  picked = async () => null as unknown,
  deletes = async () => null as unknown,
  check = { state: "ready" } as object,
  list = profiles,
} = {}) {
  let done = false;
  invoke.mockImplementation(async (command: string) => {
    if (command === "content_import_dropped") return dropped().finally(() => (done = true));
    if (command === "content_import") return picked();
    if (command === "content_delete") return deletes();
    if (command === "content_worlds") return done ? [world, imported] : [world];
    if (command === "content_packs") return done ? [pack] : [];
    if (command === "profiles_list") return list;
    if (command === "google_status") return { state: "signed_out" };
    if (command === "versions_installed") return [{ name: "1.21.72.01" }];
    if (command === "game_check") return check;
    return [];
  });
}

const drops = () => invoke.mock.calls.filter(([command]) => command === "content_import_dropped");
const outline = () => screen.queryByTestId("drop-outline");
const gone = () => vi.waitFor(() => expect(outline()).toBeNull());
const line = () => screen.queryByRole("alert")?.textContent ?? null;
const importButton = () => screen.getByRole("button", { name: "Import" });
const select = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const selectedTab = () => screen.getByRole("tab", { selected: true, hidden: true }).textContent;

async function shown(strict = false) {
  const view = render(strict ? <StrictMode><Library /></StrictMode> : <Library />);
  await screen.findByRole("button", { name: "More actions for Home base" });
  return view;
}

describe("Dropping files on the window", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    listeners.clear();
    listen = register;
  });

  it("outlines the pane while files are over the window, with one line and no file name or path", async () => {
    backend();
    await shown();
    expect(outline()).toBeNull();

    await send("enter");
    await send("over");

    expect(outline()).toHaveTextContent(/^Drop to import$/);
    expect(outline()).toHaveClass("pointer-events-none", "absolute");
    expect(document.body.innerHTML).not.toContain("someone");
    expect(document.body.innerHTML).not.toContain("Secret world");

    await send("leave");
    await gone();
    expect(drops()).toHaveLength(0);
  });

  it.each(["pointerMove", "pointerDown"] as const)(
    "drops the outline at a %s, for a drag that ends with no leave",
    async (event) => {
      backend();
      await shown();
      await send("enter");

      fireEvent[event](window);

      await gone();
    },
  );

  it("shows nothing for a drag that carries no file", async () => {
    backend();
    await shown();

    await send("enter", []);
    expect(outline()).toBeNull();
    await send("drop", []);

    expect(drops()).toHaveLength(0);
  });

  it("imports into the selected profile as Import does: spinner, reload, tab and failure line", async () => {
    const answer = deferred<unknown>();
    backend({ dropped: () => answer.promise });
    await shown();
    await send("enter");

    await send("drop");

    await gone();
    expect(drops()).toEqual([["content_import_dropped", { profileId: "p1" }]]);
    expect(importButton()).toHaveAttribute("aria-busy", "true");

    await act(async () => answer.resolve({ ...addedPack, failures: ["no_space"] }));

    expect(await within(screen.getByRole("tabpanel")).findByText("Backpacks")).toBeVisible();
    expect(selectedTab()).toBe("Add-ons");
    expect(line()).toBe("Not enough disk space");
    expect(importButton()).not.toHaveAttribute("aria-busy");
    expect(invoke.mock.calls.filter(([command]) => command === "content_import")).toHaveLength(0);
    // A busy import hides the outline by itself, so this looks once it is over and past the outline's animation.
    await act(() => new Promise((resolve) => setTimeout(resolve, 500)));
    expect(outline()).toBeNull();
  });

  it("changes nothing when the backend has no drop to give", async () => {
    backend();
    await shown();

    await send("drop");

    expect(drops()).toHaveLength(1);
    expect(line()).toBeNull();
    expect(selectedTab()).toBe("Worlds");
    expect(invoke.mock.calls.filter(([command]) => command === "content_worlds")).toHaveLength(1);
  });

  it("imports into the profile selected at the drop, and keeps the failure with it after a switch", async () => {
    const answer = deferred<unknown>();
    backend({ dropped: () => answer.promise });
    await shown();
    await select("Creative builds");

    await send("drop");
    await select("Survival");
    await act(async () => answer.resolve({ added: [], failures: ["too_large"] }));

    expect(drops()).toEqual([["content_import_dropped", { profileId: "p2" }]]);
    expect(line()).toBeNull();
    await select("Creative builds");
    expect(line()).toBe("That file is too large");
  });

  it("says to stop the game and imports nothing while the selected profile's game runs", async () => {
    backend({ check: { state: "playing", profileId: "p1" } });
    await shown();
    await vi.waitFor(() => expect(importButton()).toHaveAttribute("aria-disabled", "true"));
    await send("enter");
    expect(outline()).toBeNull();

    await send("drop");

    expect(line()).toBe("Stop the game to import");
    expect(drops()).toHaveLength(0);

    // Another profile has no game, so it offers and takes the drop.
    await select("Creative builds");
    await send("enter");
    expect(outline()).not.toBeNull();
    await send("drop");
    expect(drops()).toEqual([["content_import_dropped", { profileId: "p2" }]]);
  });

  it("shows nothing and imports nothing while an import runs, started either way", async () => {
    const answer = deferred<unknown>();
    backend({ picked: () => answer.promise });
    await shown();
    await userEvent.click(importButton());

    await send("enter");
    expect(outline()).toBeNull();
    await send("drop");

    expect(drops()).toHaveLength(0);
    await act(async () => answer.resolve(null));
  });

  it("imports once for two drops in a row", async () => {
    const answer = deferred<unknown>();
    backend({ dropped: () => answer.promise });
    await shown();

    await send("drop");
    await send("drop");

    expect(drops()).toHaveLength(1);
    await act(async () => answer.resolve(null));
  });

  it("shows nothing and imports nothing with no profile selected", async () => {
    backend({ list: [] });
    render(<Library />);
    await vi.waitFor(() => expect(screen.queryByRole("status", { name: "Loading profile" })).toBeNull());

    await send("enter");
    expect(outline()).toBeNull();
    await send("drop");

    expect(drops()).toHaveLength(0);
  });

  it("shows nothing and imports nothing while Settings is open", async () => {
    backend();
    await shown();
    await select("Settings");

    await send("enter");
    expect(outline()).toBeNull();
    await send("drop");

    expect(drops()).toHaveLength(0);
  });

  async function askToDelete() {
    await userEvent.click(screen.getByRole("button", { name: "More actions for Home base" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Delete" }));
    return within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Delete" });
  }

  async function chooseFromProfileOptions(name: string) {
    await userEvent.click(screen.getByRole("button", { name: "Profile options" }));
    await userEvent.click(await screen.findByRole("menuitem", { name }));
  }

  it.each([
    ["an item's delete confirmation", "alertdialog", askToDelete],
    ["the profile's delete confirmation", "alertdialog", () => chooseFromProfileOptions("Delete")],
    ["the Rename sheet", "dialog", () => chooseFromProfileOptions("Rename")],
    ["the New profile sheet", "dialog", () => select("New profile")],
  ] as const)("shows nothing and imports nothing under %s, and takes drops once it closes", async (_, role, open) => {
    backend();
    await shown();
    await open();
    await screen.findByRole(role);

    await send("enter");
    expect(outline()).toBeNull();
    await send("drop");
    expect(drops()).toHaveLength(0);
    expect(screen.getByRole(role)).toBeInTheDocument();

    await userEvent.click(within(screen.getByRole(role)).getByRole("button", { name: "Cancel" }));
    await send("enter");
    await vi.waitFor(() => expect(outline()).not.toBeNull());
    await send("drop");
    expect(drops()).toHaveLength(1);
  });

  it("leaves an open item's confirmation to delete its own item after a drop it ignored", async () => {
    backend();
    await shown();
    const confirm = await askToDelete();

    await send("drop");

    expect(drops()).toHaveLength(0);
    expect(confirm).not.toHaveAttribute("aria-disabled");
    fireEvent.click(confirm);
    expect(invoke.mock.calls.filter(([command]) => command === "content_delete")).toEqual([
      ["content_delete", { profileId: "p1", kind: "world", id: "w-1" }],
    ]);
  });

  // Stands for a dialog the app doesn't have yet.
  const addToPage = (tag: string, attributes: Record<string, string>) => {
    const element = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
    act(() => void document.body.append(element));
    return element;
  };

  it.each([
    ["div", { role: "dialog" }],
    ["div", { role: "alertdialog" }],
    ["div", { "aria-modal": "true" }],
    ["dialog", { open: "" }],
  ] as [string, Record<string, string>][])(
    "takes the outline away when a %s %o opens during the drag, and gives it back when it goes",
    async (tag, attributes) => {
      backend();
      await shown();
      await send("enter");
      expect(outline()).not.toBeNull();

      const later = addToPage(tag, attributes);

      await gone();
      await send("drop");
      expect(drops()).toHaveLength(0);

      await send("enter");
      expect(outline()).toBeNull();
      act(() => later.remove());
      await vi.waitFor(() => expect(outline()).not.toBeNull());
    },
  );

  it("is not held by a closed dialog that is still animating out", async () => {
    backend();
    await shown();
    const later = addToPage("div", { role: "dialog", "data-state": "open" });
    await send("enter");
    expect(outline()).toBeNull();

    act(() => later.setAttribute("data-state", "closed"));

    await vi.waitFor(() => expect(outline()).not.toBeNull());
    await send("drop");
    expect(drops()).toHaveLength(1);
    later.remove();
  });

  it("imports under an open menu", async () => {
    backend();
    await shown();
    await userEvent.click(screen.getByRole("button", { name: "Profile options" }));
    await screen.findByRole("menu");

    await send("enter");
    expect(outline()).not.toBeNull();
    await send("drop");

    expect(drops()).toHaveLength(1);
  });

  it("shows nothing and imports nothing while a delete runs with its confirmation closed", async () => {
    const answer = deferred<unknown>();
    backend({ deletes: () => answer.promise });
    await shown();
    fireEvent.click(await askToDelete());
    // Another profile closes the confirmation. The modal stops a player's pointer, so the clicks are sent directly.
    const sidebar = (name: string) => screen.getByRole("button", { name, hidden: true });
    fireEvent.click(sidebar("Creative builds"));
    await vi.waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    fireEvent.click(sidebar("Survival"));

    await send("enter");
    expect(outline()).toBeNull();
    await send("drop");
    expect(drops()).toHaveLength(0);

    await act(async () => answer.resolve(null));
    await send("drop");
    expect(drops()).toHaveLength(1);
  });

  it("stops watching the page for modals at unmount", async () => {
    const observe = vi.spyOn(MutationObserver.prototype, "observe");
    const disconnect = vi.spyOn(MutationObserver.prototype, "disconnect");
    backend();
    const view = await shown(true);
    const watchers = observe.mock.contexts.filter((_, call) =>
      observe.mock.calls[call]?.[1]?.attributeFilter?.includes("aria-modal"),
    );
    expect(watchers).not.toHaveLength(0);

    view.unmount();

    for (const watcher of watchers) expect(disconnect.mock.contexts).toContain(watcher);
    vi.restoreAllMocks();
  });

  it("keeps one listener under StrictMode and profile changes, and none after unmount", async () => {
    const registered = vi.fn(register);
    listen = registered;
    backend();
    const view = await shown(true);
    expect(listeners.size).toBe(1);

    await select("Creative builds");
    await select("Survival");
    expect(listeners.size).toBe(1);
    // StrictMode's two mounts, and nothing for the renders since.
    expect(registered).toHaveBeenCalledTimes(2);
    await send("drop");
    expect(drops()).toHaveLength(1);

    view.unmount();
    expect(listeners.size).toBe(0);
  });

  it("stops a listener that answers after unmount, and ignores it until then", async () => {
    const registered = deferred<void>();
    listen = async (emit) => {
      listeners.add(emit);
      await registered.promise;
      return () => void listeners.delete(emit);
    };
    backend();
    const view = await shown();
    view.unmount();

    await send("drop");
    expect(drops()).toHaveLength(0);
    await act(async () => registered.resolve());

    expect(listeners.size).toBe(0);
  });

  it("works without the listener when it cannot listen", async () => {
    listen = () => Promise.reject(new Error("not allowed"));
    backend({ picked: async () => addedPack });
    await shown();

    await userEvent.click(importButton());

    expect(invoke.mock.calls.filter(([command]) => command === "content_import")).toHaveLength(1);
    expect(outline()).toBeNull();
  });
});
