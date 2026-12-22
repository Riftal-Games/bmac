import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ContentTabs } from "./ContentTabs";
import { Library } from "./Library";
import { useDeleteContent } from "./useDeleteContent";
import { useImport } from "./useImport";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
  Channel: class {
    onmessage: (message: unknown) => void = () => {};
  },
}));

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative builds", version: "1.21.72.01" },
];
const world = (id: string, name: string) => ({ id, name, lastPlayed: null, hasIcon: false });
const pack = (kind: string, id: string, name: string) => ({ kind, id, name, version: null, hasIcon: false });

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

type Args = { profileId: string; kind: string; id: string };

// What the backend holds, which tests change behind the page's back.
let worlds: ReturnType<typeof world>[];
let packs: ReturnType<typeof pack>[];

function remove({ kind, id }: Args) {
  if (kind === "world") worlds = worlds.filter((each) => each.id !== id);
  else packs = packs.filter((each) => each.kind !== kind || each.id !== id);
}

function backend({
  deletes = async (args: Args) => remove(args),
  imports = async () => null as unknown,
  check = { state: "ready" },
}: {
  deletes?: (args: Args) => Promise<unknown>;
  imports?: () => Promise<unknown>;
  check?: object;
} = {}) {
  invoke.mockImplementation(async (command: string, args: Args) => {
    if (command === "content_delete") return deletes(args);
    if (command === "content_import") return imports();
    if (command === "content_worlds") return worlds;
    if (command === "content_packs") return packs;
    if (command === "profiles_list") return profiles;
    if (command === "google_status") return { state: "signed_out" };
    if (command === "versions_installed") return [{ name: "1.21.72.01" }];
    if (command === "game_check") return check;
    return [];
  });
}

type Props = { profileId?: string; gameId?: string | null };

function Tabs({ profileId = "p1", gameId = null }: Props) {
  const imports = useImport(profileId, gameId);
  const deletions = useDeleteContent(profileId, gameId);
  return <ContentTabs profileId={profileId} playing={gameId === profileId} imports={imports} deletions={deletions} />;
}

const deletesCalled = () => invoke.mock.calls.filter(([command]) => command === "content_delete").map(([, a]) => a);
const listsCalled = () => invoke.mock.calls.filter(([command]) => command === "content_worlds").length;
const menuButton = (name: string) => screen.getByRole("button", { name: `More actions for ${name}` });
const rowNames = () =>
  screen.queryAllByRole("button", { name: /^More actions for / }).map((b) => b.getAttribute("aria-label")!.slice(17));
const tab = (name: string) => screen.getByRole("tab", { name, hidden: true });
const dialog = () => screen.queryByRole("alertdialog");
const inDialog = (name: string) => within(screen.getByRole("alertdialog")).getByRole("button", { name });
const lines = () => screen.queryAllByRole("alert").map((line) => line.textContent);

/** Opens the row's menu with the keyboard, or the pointer, and chooses Delete. */
async function ask(button: HTMLElement, by: "keyboard" | "pointer" = "pointer") {
  if (by === "keyboard") {
    act(() => button.focus());
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("menuitem", { name: "Delete" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
  } else {
    await userEvent.click(button);
    await userEvent.click(await screen.findByRole("menuitem", { name: "Delete" }));
  }
  await screen.findByRole("alertdialog");
}

const confirm = () => userEvent.click(inDialog("Delete"));

// Radix hands focus back a tick after the dialog closes.
const focused = (element: () => HTMLElement) => vi.waitFor(() => expect(element()).toHaveFocus());

async function shown(props: Props = {}) {
  const view = render(<Tabs {...props} />);
  await screen.findByRole("button", { name: "More actions for Alpha" });
  return view;
}

describe("Deleting content", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    worlds = [world("a", "Alpha"), world("b", "Bravo"), world("c", "Charlie")];
    packs = [pack("behavior_pack", "a", "Rules"), pack("resource_pack", "a", "Textures")];
  });

  it("gives every row a menu with one item, Delete", async () => {
    backend();
    await shown();

    expect(rowNames()).toEqual(["Alpha", "Bravo", "Charlie"]);
    await userEvent.click(menuButton("Bravo"));

    expect(await screen.findByRole("menu")).toHaveAccessibleName("More actions for Bravo");
    expect(screen.getAllByRole("menuitem")).toHaveLength(1);
    expect(screen.getByRole("menuitem", { name: "Delete" })).not.toHaveAttribute("aria-disabled");
  });

  it("asks with the item's name, Cancel and Delete", async () => {
    backend();
    await shown();

    await ask(menuButton("Bravo"));

    expect(dialog()).toHaveAccessibleName("Delete Bravo?");
    expect(dialog()!.textContent).toBe("Delete Bravo?CancelDelete");
    await focused(() => inDialog("Cancel"));
    expect(deletesCalled()).toEqual([]);
  });

  it.each(["keyboard", "pointer"] as const)("leaves on Escape and Cancel, by %s", async (by) => {
    backend();
    await shown();

    await ask(menuButton("Bravo"), by);
    await userEvent.keyboard("{Escape}");
    expect(dialog()).toBeNull();
    await focused(() => menuButton("Bravo"));

    await ask(menuButton("Bravo"), by);
    if (by === "keyboard") await userEvent.keyboard("{Enter}");
    else await userEvent.click(inDialog("Cancel"));
    expect(dialog()).toBeNull();
    await focused(() => menuButton("Bravo"));
    expect(deletesCalled()).toEqual([]);
  });

  it.each(["keyboard", "pointer"] as const)(
    "deletes the row, reloads, and moves focus to the next row's menu, by %s",
    async (by) => {
      const answer = deferred<unknown>();
      backend({ deletes: (args) => answer.promise.then(() => remove(args)) });
      await shown();
      await ask(menuButton("Bravo"), by);

      if (by === "keyboard") {
        await userEvent.tab();
        expect(inDialog("Delete")).toHaveFocus();
        await userEvent.keyboard("{Enter}");
      } else await confirm();
      expect(dialog()).not.toBeNull();
      await act(async () => answer.resolve(null));

      expect(deletesCalled()).toEqual([{ profileId: "p1", kind: "world", id: "b" }]);
      expect(dialog()).toBeNull();
      expect(rowNames()).toEqual(["Alpha", "Charlie"]);
      expect(listsCalled()).toBe(2);
      await focused(() => menuButton("Charlie"));
      expect(lines()).toEqual([]);
    },
  );

  it("moves focus to the row before when the last row goes, and to the tab when none is left", async () => {
    worlds = [world("a", "Alpha"), world("b", "Bravo")];
    backend();
    await shown();

    await ask(menuButton("Bravo"));
    await confirm();
    await focused(() => menuButton("Alpha"));

    await ask(menuButton("Alpha"));
    await confirm();

    expect(await screen.findByText("No worlds yet")).toBeVisible();
    await focused(() => tab("Worlds"));
  });

  it("takes the row away before the reload answers", async () => {
    backend();
    await shown();
    const reload = deferred<unknown>();
    const held = invoke.getMockImplementation()!;
    invoke.mockImplementation((command: string, args: Args) =>
      command === "content_worlds" ? reload.promise : held(command, args),
    );

    await ask(menuButton("Bravo"));
    await confirm();

    await vi.waitFor(() => expect(rowNames()).toEqual(["Alpha", "Charlie"]));
  });

  it.each([
    ["Add-ons", "Rules", "behavior_pack", "Resource packs", "Textures"],
    ["Resource packs", "Textures", "resource_pack", "Add-ons", "Rules"],
  ])("deletes from %s only the pack of that kind, though ids repeat", async (from, name, kind, other, kept) => {
    backend();
    await shown();
    await userEvent.click(tab(from));

    await ask(menuButton(name));
    await confirm();

    expect(deletesCalled()).toEqual([{ profileId: "p1", kind, id: "a" }]);
    await focused(() => tab(from));
    await userEvent.click(tab(other));
    expect(rowNames()).toEqual([kept]);
    await userEvent.click(tab("Worlds"));
    expect(rowNames()).toContain("Alpha");
  });

  it("acts on the row's own id when two share a name", async () => {
    worlds = [world("a", "Alpha"), world("x", "Twin"), world("y", "Twin")];
    backend();
    await shown();
    const second = () => screen.getAllByRole("button", { name: "More actions for Twin" })[1]!;

    await ask(second());
    await userEvent.keyboard("{Escape}");
    await focused(second);
    await ask(second());
    await confirm();

    expect(deletesCalled()).toEqual([{ profileId: "p1", kind: "world", id: "y" }]);
    expect(screen.getAllByRole("button", { name: "More actions for Twin" })).toHaveLength(1);
  });

  it("makes one call however often Delete is pressed, and stays open until it answers", async () => {
    const answer = deferred<unknown>();
    backend({ deletes: () => answer.promise });
    await shown();
    await ask(menuButton("Bravo"));

    await confirm();
    await confirm();
    await userEvent.keyboard("{Enter}{Escape}");

    expect(deletesCalled()).toHaveLength(1);
    expect(inDialog("Delete")).toHaveAttribute("aria-busy", "true");
    expect(inDialog("Cancel")).toBeDisabled();
    await act(async () => answer.resolve(null));
    expect(dialog()).toBeNull();
  });

  it.each(["disk", "no_space", "folder_unwritable", "unknown_profile", "forbidden"])(
    "says it couldn't delete on %s, keeps the row and its focus",
    async (kind) => {
      backend({ deletes: () => Promise.reject(kind) });
      await shown();
      await ask(menuButton("Bravo"));

      await confirm();

      expect(lines()).toEqual(["Couldn't delete Bravo"]);
      expect(rowNames()).toEqual(["Alpha", "Bravo", "Charlie"]);
      expect(dialog()).toBeNull();
      await focused(() => menuButton("Bravo"));
    },
  );

  it("says to stop the game on a playing failure", async () => {
    backend({ deletes: () => Promise.reject("playing") });
    await shown();
    await ask(menuButton("Bravo"));

    await confirm();

    expect(lines()).toEqual(["Stop the game to delete"]);
    expect(rowNames()).toContain("Bravo");
  });

  it("only reloads the list for an unknown item", async () => {
    backend({
      deletes: async (args) => {
        remove(args);
        throw "unknown_item";
      },
    });
    await shown();
    await ask(menuButton("Bravo"));

    await confirm();

    expect(rowNames()).toEqual(["Alpha", "Charlie"]);
    expect(listsCalled()).toBe(2);
    expect(lines()).toEqual([]);
    await focused(() => menuButton("Charlie"));
  });

  it("drops the line on the next confirmed delete, not on a cancelled one", async () => {
    const answers = ["disk"];
    backend({
      deletes: async (args) => {
        const failure = answers.shift();
        if (failure) throw failure;
        remove(args);
      },
    });
    await shown();
    await ask(menuButton("Bravo"));
    await confirm();

    await ask(menuButton("Alpha"));
    await userEvent.keyboard("{Escape}");
    expect(lines()).toEqual(["Couldn't delete Bravo"]);

    await ask(menuButton("Alpha"));
    await confirm();
    expect(lines()).toEqual([]);
  });

  it("drops the line once a reload no longer lists its item", async () => {
    backend({ deletes: () => Promise.reject("disk"), imports: async () => ({ added: [], failures: [] }) });
    await shown();
    await ask(menuButton("Bravo"));
    await confirm();
    expect(lines()).toEqual(["Couldn't delete Bravo"]);

    worlds = [world("a", "Alpha")];
    await userEvent.click(screen.getByRole("button", { name: "Import" }));

    await vi.waitFor(() => expect(lines()).toEqual([]));
  });

  it("keeps a failure under its own profile, also when that profile isn't shown as it fails", async () => {
    const answer = deferred<unknown>();
    backend({ deletes: () => answer.promise });
    const { rerender } = await shown();
    await ask(menuButton("Bravo"));
    await confirm();

    rerender(<Tabs profileId="p2" />);
    expect(dialog()).toBeNull();
    await act(async () => answer.reject("disk"));
    await screen.findByRole("button", { name: "More actions for Alpha" });
    expect(lines()).toEqual([]);

    rerender(<Tabs />);
    expect(lines()).toEqual(["Couldn't delete Bravo"]);
    await screen.findByRole("button", { name: "More actions for Alpha" });
    expect(lines()).toEqual(["Couldn't delete Bravo"]);
  });

  it("does not let an old call's answer close a newer confirmation or take its row", async () => {
    const answer = deferred<unknown>();
    backend({ deletes: () => answer.promise });
    const { rerender } = await shown();
    await ask(menuButton("Bravo"));
    await confirm();
    rerender(<Tabs profileId="p2" />);
    await ask(await screen.findByRole("button", { name: "More actions for Bravo" }));

    await act(async () => answer.resolve(null));

    expect(dialog()).toHaveAccessibleName("Delete Bravo?");
    await userEvent.keyboard("{Escape}");
    expect(rowNames()).toEqual(["Alpha", "Bravo", "Charlie"]);
  });

  it("closes the confirmation unused when another profile is shown, and does not bring it back", async () => {
    backend();
    const { rerender } = await shown();
    await ask(menuButton("Bravo"));

    rerender(<Tabs profileId="p2" />);
    expect(dialog()).toBeNull();
    rerender(<Tabs />);
    await screen.findByRole("button", { name: "More actions for Alpha" });

    expect(dialog()).toBeNull();
    expect(deletesCalled()).toEqual([]);
  });

  it("keeps the confirmation on its item through a reload that moves it, after its game ends", async () => {
    backend();
    const { rerender } = await shown();
    await ask(menuButton("Bravo"));
    rerender(<Tabs gameId="p1" />);
    worlds = [world("n", "New"), ...worlds];

    rerender(<Tabs />);
    await screen.findByText("New");

    expect(dialog()).toHaveAccessibleName("Delete Bravo?");
    await confirm();
    expect(deletesCalled()).toEqual([{ profileId: "p1", kind: "world", id: "b" }]);
  });

  it.each([
    ["its item is gone", "Charlie", () => [world("a", "Alpha"), world("c", "Charlie")]],
    ["its id now has another name", "Other", () => [world("a", "Alpha"), world("b", "Other"), world("c", "Charlie")]],
  ])("closes the confirmation unused when a reload shows %s", async (_, focus, next) => {
    backend();
    const { rerender } = await shown();
    await ask(menuButton("Bravo"));
    rerender(<Tabs gameId="p1" />);
    worlds = next();

    rerender(<Tabs />);

    await vi.waitFor(() => expect(dialog()).toBeNull());
    expect(deletesCalled()).toEqual([]);
    await focused(() => menuButton(focus));
  });

  it("keeps the confirmation through an import that switches the tab, and deletes its own item", async () => {
    const imported = deferred<unknown>();
    backend({ imports: () => imported.promise });
    await shown();
    await ask(menuButton("Bravo"));
    await act(async () => screen.getByRole("button", { name: "Import", hidden: true }).click());

    await act(async () =>
      imported.resolve({ added: [{ kind: "behavior_pack", id: "a", name: "Rules" }], failures: ["not_content"] }),
    );
    await vi.waitFor(() => expect(tab("Add-ons")).toHaveAttribute("aria-selected", "true"));

    expect(dialog()).toHaveAccessibleName("Delete Bravo?");
    await confirm();
    expect(deletesCalled()).toEqual([{ profileId: "p1", kind: "world", id: "b" }]);
    await focused(() => tab("Add-ons"));
    expect(rowNames()).toEqual(["Rules"]);
    expect(lines()).toEqual(["That file isn't a world or pack"]);
  });

  it("keeps both an import's line and a delete's", async () => {
    backend({ imports: () => Promise.reject("no_space"), deletes: () => Promise.reject("disk") });
    await shown();
    await ask(menuButton("Bravo"));
    await confirm();
    await userEvent.click(screen.getByRole("button", { name: "Import" }));

    await vi.waitFor(() => expect(lines()).toEqual(["Not enough disk space", "Couldn't delete Bravo"]));
  });

  it("turns Delete off while the game runs, with its reason in reach of a screen reader", async () => {
    backend();
    await shown({ gameId: "p1" });

    act(() => menuButton("Bravo").focus());
    await userEvent.keyboard("{Enter}");
    const item = await screen.findByRole("menuitem", { name: "Delete" });

    expect(item).toHaveFocus();
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).toHaveAccessibleDescription("Stop the game to delete");

    await userEvent.keyboard("{Enter}");
    await userEvent.click(item);
    expect(dialog()).toBeNull();
    expect(deletesCalled()).toEqual([]);
  });

  it("leaves Delete on while another profile's game runs", async () => {
    backend();
    await shown({ gameId: "p2" });
    await ask(menuButton("Bravo"));
    await confirm();

    expect(deletesCalled()).toHaveLength(1);
  });

  it("calls nothing when the game started while the confirmation was open, and says to stop it", async () => {
    backend();
    const { rerender } = await shown();
    await ask(menuButton("Bravo"));

    rerender(<Tabs gameId="p1" />);
    expect(dialog()).toHaveAccessibleName("Delete Bravo?");
    await confirm();

    expect(deletesCalled()).toEqual([]);
    expect(dialog()).toBeNull();
    expect(lines()).toEqual(["Stop the game to delete"]);
    await focused(() => menuButton("Bravo"));

    rerender(<Tabs />);
    expect(lines()).toEqual([]);
  });

  it("keeps any other line when the game ends", async () => {
    backend({ deletes: () => Promise.reject("disk") });
    const { rerender } = await shown();
    await ask(menuButton("Bravo"));
    await confirm();

    rerender(<Tabs gameId="p1" />);
    rerender(<Tabs />);

    expect(lines()).toEqual(["Couldn't delete Bravo"]);
  });

  it("is off in the library while the profile's game is starting", async () => {
    backend();
    const held = invoke.getMockImplementation()!;
    invoke.mockImplementation((command: string, args: Args) => {
      if (command === "google_status") return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      if (command === "google_setup") return Promise.resolve({ state: "not_required" });
      if (command === "game_launch") return new Promise(() => {});
      return held(command, args);
    });
    render(<Library />);
    await screen.findByRole("button", { name: "More actions for Alpha" });
    const play = await screen.findByRole("button", { name: "Play" });
    await vi.waitFor(() => expect(play).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(play);
    await vi.waitFor(() => expect(invoke.mock.calls.some(([command]) => command === "game_launch")).toBe(true));

    await userEvent.click(menuButton("Alpha"));
    const item = await screen.findByRole("menuitem", { name: "Delete" });

    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).toHaveAccessibleDescription("Stop the game to delete");
  });

  it("is off in the library for the profile whose game runs, and keeps a failure across Settings", async () => {
    backend({ deletes: () => Promise.reject("disk"), check: { state: "playing", profileId: "p1" } });
    render(<Library />);
    await userEvent.click(await screen.findByRole("button", { name: "More actions for Alpha" }));
    await vi.waitFor(() =>
      expect(screen.getByRole("menuitem", { name: "Delete" })).toHaveAttribute("aria-disabled", "true"),
    );
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Creative builds" }));
    await ask(await screen.findByRole("button", { name: "More actions for Alpha" }));
    await confirm();
    expect(lines()).toContain("Couldn't delete Alpha");
    expect(deletesCalled()).toEqual([{ profileId: "p2", kind: "world", id: "a" }]);

    await userEvent.click(screen.getByRole("button", { name: "Settings" }));
    await userEvent.click(screen.getByRole("button", { name: "Creative builds" }));
    await screen.findByRole("button", { name: "More actions for Alpha" });
    expect(lines()).toContain("Couldn't delete Alpha");
  });
});

/** Starts an import that the test answers, and leaves it running. */
async function startImport() {
  await userEvent.click(screen.getByRole("button", { name: "Import" }));
}

/** Holds back the next list answers until the test releases them. */
function holdLists(commands = ["content_worlds", "content_packs"]) {
  const gate = deferred<unknown>();
  const answer = invoke.getMockImplementation()!;
  invoke.mockImplementation((command: string, args: Args) =>
    commands.includes(command) ? gate.promise.then(() => answer(command, args)) : answer(command, args),
  );
  return {
    open: () => gate.resolve(null),
    release: () => act(async () => gate.resolve(null)),
    fail: () => act(async () => gate.reject("disk")),
  };
}

const unchanged = { added: [], failures: [] };

async function openMenu(name: string) {
  await userEvent.click(menuButton(name));
  return screen.findByRole("menuitem", { name: "Delete" });
}

describe("Delete while an import runs", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    worlds = [world("a", "Alpha"), world("b", "Bravo")];
    packs = [pack("behavior_pack", "u", "Rules")];
  });

  it("is off in the row menu, says so to a screen reader and adds no copy", async () => {
    backend({ imports: () => new Promise(() => {}) });
    await shown();
    await startImport();

    act(() => menuButton("Alpha").focus());
    await userEvent.keyboard("{Enter}");
    const item = await screen.findByRole("menuitem", { name: "Delete" });

    expect(item).toHaveFocus();
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("menu").textContent).toBe("Delete");
    await userEvent.keyboard("{Enter}");
    expect(dialog()).toBeNull();
  });

  it("deletes nothing from an open confirmation until the import has ended and the lists have loaded", async () => {
    const second = deferred<unknown>();
    backend({ imports: () => second.promise });
    await shown();
    await ask(menuButton("Bravo"));
    expect(inDialog("Delete")).not.toHaveAttribute("aria-disabled");
    await act(async () => screen.getByRole("button", { name: "Import", hidden: true }).click());

    expect(inDialog("Delete")).toHaveAttribute("aria-disabled", "true");
    await confirm();
    const lists = holdLists();
    await act(async () => second.resolve(unchanged));
    expect(inDialog("Delete")).toHaveAttribute("aria-disabled", "true");
    await confirm();
    expect(deletesCalled()).toEqual([]);

    await lists.release();

    expect(inDialog("Delete")).not.toHaveAttribute("aria-disabled");
    await confirm();
    expect(deletesCalled()).toEqual([{ profileId: "p1", kind: "world", id: "b" }]);
  });

  it("closes the confirmation when the import put another pack under its id", async () => {
    const imported = deferred<unknown>();
    backend({ imports: () => imported.promise });
    await shown();
    await userEvent.click(tab("Add-ons"));
    await ask(menuButton("Rules"));
    await act(async () => screen.getByRole("button", { name: "Import", hidden: true }).click());

    packs = [pack("behavior_pack", "u", "Rules Two")];
    await confirm();
    const added = [{ kind: "behavior_pack", id: "u", name: "Rules Two" }];
    await act(async () => imported.resolve({ added, failures: [] }));

    await vi.waitFor(() => expect(dialog()).toBeNull());
    expect(deletesCalled()).toEqual([]);
    await focused(() => menuButton("Rules Two"));
  });

  it("deletes nothing when Delete is pressed as soon as the replaced pack is drawn", async () => {
    const imported = deferred<unknown>();
    backend({ imports: () => imported.promise });
    await shown();
    await userEvent.click(tab("Add-ons"));
    await ask(menuButton("Rules"));
    await act(async () => screen.getByRole("button", { name: "Import", hidden: true }).click());
    // The worlds answer first, so the packs' answer is what turns Delete back on.
    const lists = holdLists(["content_packs"]);
    packs = [pack("behavior_pack", "u", "Rules Two")];
    await act(async () => imported.resolve(unchanged));
    const drawn = deferred<unknown>();
    const observer = new MutationObserver(() => {
      if (document.querySelector('[aria-label="More actions for Rules Two"]') === null) return;
      observer.disconnect();
      const buttons = [...document.querySelectorAll<HTMLElement>('[role="alertdialog"] button')];
      buttons.find((button) => button.textContent === "Delete")?.click();
      drawn.resolve(null);
    });
    observer.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });

    // Outside act, which would run every effect before the press; a browser can take it between a draw and them.
    const environment = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const acting = environment.IS_REACT_ACT_ENVIRONMENT;
    environment.IS_REACT_ACT_ENVIRONMENT = false;
    try {
      void lists.open();
      await drawn.promise;
    } finally {
      environment.IS_REACT_ACT_ENVIRONMENT = acting;
    }

    await vi.waitFor(() => expect(dialog()).toBeNull());
    expect(deletesCalled()).toEqual([]);
  });

  it.each([
    ["worlds", "content_worlds", "Add-ons", "Rules"],
    ["packs", "content_packs", "Worlds", "Alpha"],
  ])("is off while only the %s are loading again", async (_, command, shownTab, name) => {
    const imported = deferred<unknown>();
    backend({ imports: () => imported.promise });
    await shown();
    await startImport();
    const lists = holdLists([command]);
    await act(async () => imported.resolve(unchanged));
    await userEvent.click(tab(shownTab));

    expect(await openMenu(name)).toHaveAttribute("aria-disabled", "true");

    await lists.release();
    expect(screen.getByRole("menuitem", { name: "Delete" })).not.toHaveAttribute("aria-disabled");
  });

  it("is on again at once after a cancelled import", async () => {
    const imported = deferred<unknown>();
    backend({ imports: () => imported.promise });
    await shown();
    await startImport();

    await act(async () => imported.resolve(null));

    expect(await openMenu("Alpha")).not.toHaveAttribute("aria-disabled");
  });

  it("is on again after a failed import, once the lists have loaded", async () => {
    const imported = deferred<unknown>();
    backend({ imports: () => imported.promise });
    await shown();
    await startImport();
    const lists = holdLists();

    await act(async () => imported.reject("disk"));
    expect(await openMenu("Alpha")).toHaveAttribute("aria-disabled", "true");

    await lists.release();
    expect(screen.getByRole("menuitem", { name: "Delete" })).not.toHaveAttribute("aria-disabled");
  });

  it("closes the confirmation when the reload fails, and is on again for what does load", async () => {
    const imported = deferred<unknown>();
    backend({ imports: () => imported.promise });
    await shown();
    await ask(menuButton("Bravo"));
    await act(async () => screen.getByRole("button", { name: "Import", hidden: true }).click());
    const lists = holdLists(["content_worlds"]);
    await act(async () => imported.resolve(unchanged));

    await lists.fail();

    expect(dialog()).toBeNull();
    expect(deletesCalled()).toEqual([]);
    await focused(() => tab("Worlds"));

    await userEvent.click(tab("Add-ons"));
    expect(await openMenu("Rules")).not.toHaveAttribute("aria-disabled");
    await userEvent.keyboard("{Escape}");

    backend();
    await userEvent.click(tab("Worlds"));
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    await screen.findByRole("button", { name: "More actions for Bravo" });
    await ask(menuButton("Bravo"));
    await confirm();
    expect(deletesCalled()).toHaveLength(1);
  });

  it("is on for a profile whose import it isn't", async () => {
    backend({ imports: () => new Promise(() => {}) });
    const { rerender } = await shown();
    await startImport();

    rerender(<Tabs profileId="p2" />);
    await screen.findByRole("button", { name: "More actions for Alpha" });
    await ask(menuButton("Alpha"));
    await confirm();

    expect(deletesCalled()).toEqual([{ profileId: "p2", kind: "world", id: "a" }]);
  });

  it("keeps an import from starting while a delete in that profile is unanswered", async () => {
    const answer = deferred<unknown>();
    backend({ deletes: () => answer.promise });
    const { rerender } = await shown();
    await ask(menuButton("Bravo"));
    await confirm();
    const importButton = () => screen.getByRole("button", { name: "Import" });
    const imports = () => invoke.mock.calls.filter(([command]) => command === "content_import").length;

    rerender(<Tabs profileId="p2" />);
    expect(importButton()).not.toHaveAttribute("aria-disabled");
    rerender(<Tabs />);
    await startImport();

    expect(importButton()).toHaveAttribute("aria-disabled", "true");
    expect(imports()).toBe(0);

    await act(async () => answer.resolve(null));
    expect(importButton()).not.toHaveAttribute("aria-disabled");
    await startImport();
    expect(imports()).toBe(1);
  });
});

describe("Guards on what a confirmation and a delete act on", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    worlds = [world("a", "Alpha"), world("c", "Charlie"), world("d", "Delta")];
    packs = [pack("behavior_pack", "u", "Same"), pack("resource_pack", "u", "Same")];
  });

  it.each([
    ["has another name", () => [pack("behavior_pack", "u", "Other"), pack("resource_pack", "u", "Same")]],
    ["is gone, though the other kind holds its id and name", () => [pack("resource_pack", "u", "Same")]],
  ])("closes a pack's confirmation when a reload shows it %s", async (_, next) => {
    backend();
    const { rerender } = await shown();
    await userEvent.click(tab("Add-ons"));
    await ask(menuButton("Same"));
    rerender(<Tabs gameId="p1" />);
    packs = next();

    rerender(<Tabs />);

    await vi.waitFor(() => expect(dialog()).toBeNull());
    expect(deletesCalled()).toEqual([]);
  });

  it("takes only that kind's row off before the reload answers", async () => {
    backend();
    await shown();
    await userEvent.click(tab("Add-ons"));
    await ask(menuButton("Same"));
    holdLists();

    await confirm();

    await vi.waitFor(() => expect(rowNames()).toEqual([]));
    await userEvent.click(tab("Resource packs"));
    expect(rowNames()).toEqual(["Same"]);
  });

  it("moves focus by the row's place when it is deleted, not when its menu opened", async () => {
    backend();
    const { rerender } = await shown();
    await ask(menuButton("Charlie"));
    rerender(<Tabs gameId="p1" />);
    worlds = [world("n", "New"), ...worlds];
    rerender(<Tabs />);
    await screen.findByText("New");

    await confirm();

    await focused(() => menuButton("Delta"));
  });

  it.each([
    ["an add-on", "Add-ons", "behavior_pack"],
    ["a resource pack", "Resource packs", "resource_pack"],
  ])("moves focus by %s's place in its own list when it is deleted", async (_, shownTab, kind) => {
    const own = ["Alef", "Bet", "Gimel"].map((name) => pack(kind, `${kind}-${name}`, name));
    const other = kind === "behavior_pack" ? "resource_pack" : "behavior_pack";
    packs = [...own, pack(other, `${other}-x`, "Elsewhere")];
    backend();
    const { rerender } = await shown();
    await userEvent.click(tab(shownTab));
    await ask(menuButton("Bet"));
    rerender(<Tabs gameId="p1" />);
    packs = [pack(kind, `${kind}-New`, "New"), ...packs];
    rerender(<Tabs />);
    await screen.findByText("New");

    await confirm();

    await focused(() => menuButton("Gimel"));
  });

  it("stays open while its call is unanswered, though a reload no longer lists the item", async () => {
    const answer = deferred<unknown>();
    backend({ deletes: () => answer.promise });
    const { rerender } = await shown();
    await ask(menuButton("Charlie"));
    await confirm();
    rerender(<Tabs gameId="p1" />);
    worlds = [world("a", "Alpha"), world("d", "Delta")];

    rerender(<Tabs />);
    await vi.waitFor(() => expect(screen.queryByText("Charlie")).toBeNull());

    expect(inDialog("Delete")).toHaveAttribute("aria-busy", "true");
    await act(async () => answer.resolve(null));
    expect(dialog()).toBeNull();
    await focused(() => menuButton("Delta"));
  });
});
