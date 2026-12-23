import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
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

type Profile = { id: string; name: string; version: string | null };

const twoProfiles: Profile[] = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Fresh", version: null },
];

// Profiles live in a store the commands share, so the list read after a change holds it. `rename` and `remove`
// stand in for the backend's own answer when a test needs it to fail or wait.
function backend({
  start = twoProfiles,
  rename,
  remove,
}: {
  start?: Profile[];
  /** `drop` takes a profile out of the store, as another bmac deleting it would. */
  rename?: (id: string, name: string, drop: (id: string) => void) => Promise<unknown>;
  remove?: (id: string) => Promise<unknown>;
} = {}) {
  let store = start.map((profile) => ({ ...profile }));
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return Promise.resolve(store);
      case "profiles_rename": {
        const id = String(args?.id);
        const name = String(args?.name);
        if (rename) {
          return rename(id, name, (gone) => {
            store = store.filter((profile) => profile.id !== gone);
          });
        }
        store = store.map((profile) => (profile.id === id ? { ...profile, name } : profile));
        return Promise.resolve(store.find((profile) => profile.id === id));
      }
      case "profiles_delete": {
        const id = String(args?.id);
        if (remove) return remove(id);
        store = store.filter((profile) => profile.id !== id);
        return Promise.resolve(null);
      }
      case "versions_installed":
        return Promise.resolve([{ name: "1.21.72.01" }]);
      case "versions_remote":
        return Promise.resolve([]);
      case "content_worlds":
        return Promise.resolve([]);
      case "game_check":
        return Promise.resolve({ state: "ready" });
      case "game_launch":
        return new Promise(() => {});
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
}

// An open dialog hides the frame from the accessibility tree, so the frame's parts are found by attribute.
const nav = () => document.querySelector<HTMLElement>('nav[aria-label="Library"]')!;
const pane = () => screen.getByTestId("profile-pane");
const optionsButton = () => document.querySelector<HTMLButtonElement>('button[aria-label="Profile options"]')!;
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);
const heading = () => pane().querySelector("h1");
const sendGame = (message: object) => act(() => channels.at(-1)!.onmessage(message));

async function openMenu() {
  await within(nav()).findByRole("button", { name: "Survival" });
  await userEvent.click(screen.getByRole("button", { name: "Profile options" }));
  return screen.findByRole("menu");
}

async function choose(name: "Rename" | "Delete") {
  const menu = await openMenu();
  await userEvent.click(within(menu).getByRole("menuitem", { name }));
}

describe("The profile options menu", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  it("sits right of the profile's name and offers Rename, Window size, Duplicate and Delete", async () => {
    backend();
    render(<Library />);
    const menu = await openMenu();

    expect(heading()?.nextElementSibling).toBe(optionsButton());
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Rename",
      "Window size",
      "Duplicate",
      "Delete",
    ]);
    expect(within(menu).getByRole("menuitem", { name: "Delete" })).not.toHaveAttribute("aria-disabled");
  });

  it("opens from the keyboard too", async () => {
    backend();
    render(<Library />);
    await within(nav()).findByRole("button", { name: "Survival" });
    screen.getByRole("button", { name: "Profile options" }).focus();

    await userEvent.keyboard("{Enter}");

    const menu = await screen.findByRole("menu");
    await vi.waitFor(() => expect(within(menu).getByRole("menuitem", { name: "Rename" })).toHaveFocus());
  });

  describe("Rename", () => {
    it("opens a sheet with the name selected, renames once, and gives focus back to the options button", async () => {
      backend();
      render(<Library />);
      await choose("Rename");

      const sheet = await screen.findByRole("dialog", { name: "Rename profile" });
      const field = within(sheet).getByRole<HTMLInputElement>("textbox", { name: "Name" });
      expect(field).toHaveValue("Survival");
      expect(field).toHaveFocus();
      expect([field.selectionStart, field.selectionEnd]).toEqual([0, "Survival".length]);

      // Typing over the selection replaces the whole name.
      await userEvent.keyboard("  Hardcore  ");
      await userEvent.click(within(sheet).getByRole("button", { name: "Rename" }));

      await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      expect(calls("profiles_rename")).toEqual([["profiles_rename", { id: "p1", name: "Hardcore" }]]);
      expect(heading()).toHaveTextContent("Hardcore");
      expect(within(nav()).getByRole("button", { name: "Hardcore" })).toHaveAttribute("aria-current", "page");
      expect(optionsButton()).toHaveFocus();
    });

    it("keeps Rename off for an empty or too long name, saying why, and calls nothing", async () => {
      backend();
      render(<Library />);
      await choose("Rename");
      const sheet = await screen.findByRole("dialog", { name: "Rename profile" });
      const field = within(sheet).getByRole("textbox", { name: "Name" });
      const button = within(sheet).getByRole("button", { name: "Rename" });

      await userEvent.clear(field);
      expect(within(sheet).getByText("Enter a name")).toBeVisible();
      expect(button).toHaveAttribute("aria-disabled", "true");
      await userEvent.click(button);

      await userEvent.type(field, "é".repeat(41));
      expect(within(sheet).getByText("Use 40 characters or fewer")).toBeVisible();
      expect(field).toHaveAttribute("aria-invalid", "true");
      await userEvent.keyboard("{Enter}");

      expect(calls("profiles_rename")).toHaveLength(0);
      expect(sheet).toBeInTheDocument();
    });

    it("closes on Cancel or an unchanged name without a call, with focus on the options button", async () => {
      backend();
      render(<Library />);
      await choose("Rename");
      await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancel" }));
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(optionsButton()).toHaveFocus();

      await choose("Rename");
      await userEvent.keyboard("{Enter}");
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(optionsButton()).toHaveFocus();
      expect(calls("profiles_rename")).toHaveLength(0);
    });

    it("stays open with one line when renaming fails, keeping the old name", async () => {
      backend({ rename: () => Promise.reject("bad_profile_name") });
      render(<Library />);
      await choose("Rename");
      const sheet = await screen.findByRole("dialog", { name: "Rename profile" });
      await userEvent.type(within(sheet).getByRole("textbox", { name: "Name" }), "Taken");
      await userEvent.click(within(sheet).getByRole("button", { name: "Rename" }));

      expect(await within(sheet).findByRole("alert")).toHaveTextContent("Choose another name.");
      expect(within(sheet).getAllByRole("alert")).toHaveLength(1);
      expect(calls("profiles_rename")).toHaveLength(1);
      expect(heading()).toHaveTextContent("Survival");
    });

    it("closes and drops the profile when it no longer exists, focusing the first one left", async () => {
      backend({
        rename: (id, _name, drop) => {
          drop(id);
          return Promise.reject("unknown_profile");
        },
      });
      render(<Library />);
      await choose("Rename");
      const sheet = await screen.findByRole("dialog", { name: "Rename profile" });
      await userEvent.keyboard("Gone");
      await userEvent.click(within(sheet).getByRole("button", { name: "Rename" }));

      await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      expect(within(nav()).queryByRole("button", { name: "Survival" })).toBeNull();
      const first = within(nav()).getByRole("button", { name: "Fresh" });
      expect(first).toHaveAttribute("aria-current", "page");
      expect(first).toHaveFocus();
      expect(screen.queryByRole("alert")).toBeNull();
    });

    it("stays open and busy while the rename runs", async () => {
      backend({ rename: () => new Promise(() => {}) });
      render(<Library />);
      await choose("Rename");
      const sheet = await screen.findByRole("dialog", { name: "Rename profile" });
      await userEvent.type(within(sheet).getByRole("textbox", { name: "Name" }), "Slow");
      const button = within(sheet).getByRole("button", { name: "Rename" });

      await userEvent.click(button);
      expect(button).toHaveAttribute("aria-busy", "true");
      await userEvent.keyboard("{Escape}");
      await userEvent.click(button);

      expect(sheet).toBeInTheDocument();
      expect(calls("profiles_rename")).toHaveLength(1);
    });
  });

  describe("Delete", () => {
    it("asks the question and says what goes too, with Cancel and Delete, and Cancel deletes nothing", async () => {
      backend();
      render(<Library />);
      await choose("Delete");

      const confirm = await screen.findByRole("alertdialog", { name: "Delete Survival?" });
      expect(confirm).toHaveTextContent(/^Delete Survival\?Its worlds and packs are deleted too\.CancelDelete$/);
      expect(within(confirm).getAllByRole("button").map((button) => button.textContent)).toEqual([
        "Cancel",
        "Delete",
      ]);

      await userEvent.click(within(confirm).getByRole("button", { name: "Cancel" }));
      expect(screen.queryByRole("alertdialog")).toBeNull();
      expect(calls("profiles_delete")).toHaveLength(0);
      expect(optionsButton()).toHaveFocus();
    });

    it("deletes once, then selects and focuses the first remaining profile", async () => {
      backend();
      render(<Library />);
      await choose("Delete");
      const confirm = await screen.findByRole("alertdialog", { name: "Delete Survival?" });

      await userEvent.click(within(confirm).getByRole("button", { name: "Delete" }));

      await vi.waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
      expect(calls("profiles_delete")).toEqual([["profiles_delete", { id: "p1", withData: true }]]);
      expect(within(nav()).queryByRole("button", { name: "Survival" })).toBeNull();
      const first = within(nav()).getByRole("button", { name: "Fresh" });
      expect(first).toHaveAttribute("aria-current", "page");
      expect(first).toHaveFocus();
      expect(heading()).toHaveTextContent("Fresh");
    });

    it("stays open and busy while the delete runs, and deletes only once", async () => {
      backend({ remove: () => new Promise(() => {}) });
      render(<Library />);
      await choose("Delete");
      const confirm = await screen.findByRole("alertdialog");
      const button = within(confirm).getByRole("button", { name: "Delete" });

      await userEvent.click(button);
      expect(button).toHaveAttribute("aria-busy", "true");
      await userEvent.keyboard("{Escape}");
      await userEvent.click(button);

      expect(confirm).toBeInTheDocument();
      expect(calls("profiles_delete")).toHaveLength(1);
    });

    it("keeps the profile and shows one line in its header when deleting fails", async () => {
      backend({ remove: () => Promise.reject("disk") });
      render(<Library />);
      await choose("Delete");
      await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Delete" }));

      await vi.waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
      expect(within(pane()).getByRole("alert")).toHaveTextContent("Couldn't delete the profile. Try again.");
      expect(within(pane()).getAllByRole("alert")).toHaveLength(1);
      expect(within(nav()).getByRole("button", { name: "Survival" })).toHaveAttribute("aria-current", "page");
      expect(optionsButton()).toHaveFocus();
    });

    it("is off with the reason when only one profile is left, and opens nothing", async () => {
      backend({ start: twoProfiles.slice(0, 1) });
      render(<Library />);
      const menu = await openMenu();

      const item = within(menu).getByRole("menuitem", { name: "Delete" });
      expect(item).toHaveAttribute("aria-disabled", "true");
      expect(item).toHaveAccessibleDescription("Keep at least one profile");
      await userEvent.click(item);

      expect(screen.queryByRole("alertdialog")).toBeNull();
      expect(calls("profiles_delete")).toHaveLength(0);
    });

    it("is off for every profile while a game runs, saying why, and on again once the game ends", async () => {
      backend();
      render(<Library />);
      await within(nav()).findByRole("button", { name: "Survival" });
      const play = await within(pane()).findByRole("button", { name: "Play" });
      await vi.waitFor(() => expect(play).not.toHaveAttribute("aria-disabled"));
      await userEvent.click(play);
      sendGame({ event: "started" });
      await within(pane()).findByRole("button", { name: "Stop" });

      let menu = await openMenu();
      let item = within(menu).getByRole("menuitem", { name: "Delete" });
      expect(item).toHaveAttribute("aria-disabled", "true");
      expect(item).toHaveAccessibleDescription("Stop the game first");
      await userEvent.click(item);
      expect(screen.queryByRole("alertdialog")).toBeNull();
      await userEvent.keyboard("{Escape}");

      // The backend removes no profile's data while any game runs.
      await userEvent.click(within(nav()).getByRole("button", { name: "Fresh" }));
      menu = await openMenu();
      expect(within(menu).getByRole("menuitem", { name: "Delete" })).toHaveAccessibleDescription("Stop the game first");
      await userEvent.keyboard("{Escape}");

      await userEvent.click(within(nav()).getByRole("button", { name: "Survival" }));
      sendGame({ event: "exited", outcome: "quit" });
      await within(pane()).findByRole("button", { name: "Play" });
      menu = await openMenu();
      item = within(menu).getByRole("menuitem", { name: "Delete" });
      expect(item).not.toHaveAttribute("aria-disabled");
      expect(item).not.toHaveAccessibleDescription();
      expect(calls("profiles_delete")).toHaveLength(0);
    });
  });
});
