import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Library } from "./Library";
import { deleteProfileWarning } from "./profileText";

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

const UNNUMBERED = "Its worlds and packs are deleted too.";

type Profile = { id: string; name: string; version: string | null };

const three: Profile[] = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative", version: "1.21.72.01" },
  { id: "p3", name: "Fresh", version: null },
];

const worlds = (count: number) =>
  Array.from({ length: count }, (_, n) => ({ id: `w${n}`, name: `World ${n}`, lastPlayed: null, hasIcon: false }));

type Deferred = { resolve: (value: unknown) => void; reject: (kind: string) => void };

/**
 * `counts` is how many worlds each profile has; `read` overrides how one is answered. Deletes and imports stay open
 * until a test settles them.
 */
function backend({
  counts = { p1: 3, p2: 1, p3: 0 },
  read,
}: {
  counts?: Record<string, number>;
  read?: (id: string) => Promise<unknown>;
} = {}) {
  let store = three.map((profile) => ({ ...profile }));
  let lists: (() => Promise<unknown>) | null = null;
  let check: { state: string; profileId?: string } = { state: "ready" };
  const held = { delete: null as Deferred | null, import: null as Deferred | null, copy: null as Deferred | null };
  const hold = (which: keyof typeof held) =>
    new Promise((resolve, reject) => {
      held[which] = { resolve, reject };
    });
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return lists ? lists() : Promise.resolve(store);
      case "profiles_delete":
        return hold("delete");
      case "content_import":
        return hold("import");
      case "profiles_duplicate":
        return hold("copy");
      case "content_worlds": {
        const id = String(args?.profileId);
        return read ? read(id) : Promise.resolve(worlds(counts[id] ?? 0));
      }
      case "content_packs":
        return Promise.resolve([]);
      case "versions_installed":
        return Promise.resolve([{ name: "1.21.72.01" }]);
      case "versions_remote":
        return Promise.resolve([]);
      case "game_check":
        return Promise.resolve(check);
      case "game_launch":
        return new Promise(() => {});
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
  const drop = (id: string) => {
    store = store.filter((profile) => profile.id !== id);
  };
  return {
    drop,
    rename: (id: string, name: string) => {
      store = store.map((profile) => (profile.id === id ? { ...profile, name } : profile));
    },
    failLists: () => {
      lists = () => Promise.reject("disk");
    },
    /**
     * After a failed delete two list reads run: the dialog's own, asked first, and the frame's. This holds one of
     * them until the returned call fails it, and fails every other at once.
     */
    holdListRead: (which: "dialog" | "frame") => {
      let fail = () => {};
      let calls = 0;
      lists = () => {
        calls += 1;
        if (calls !== (which === "dialog" ? 1 : 2)) return Promise.reject("disk");
        return new Promise((_, reject) => {
          fail = () => reject("disk");
        });
      };
      return () => act(async () => fail());
    },
    endGame: () => {
      check = { state: "ready" };
    },
    succeed: (id: string) =>
      act(async () => {
        drop(id);
        held.delete!.resolve(null);
      }),
    fail: (kind: string, { gone }: { gone?: string } = {}) =>
      act(async () => {
        // The game check agrees with a refusal for a running game, here another profile's.
        if (kind === "playing") check = { state: "playing", profileId: "p2" };
        if (gone) drop(gone);
        held.delete!.reject(kind);
      }),
    /** A duplicate that ends has the frame read the list again, whatever is open. */
    finishCopy: () => act(async () => held.copy!.resolve({ id: "p4", name: "Survival copy", version: null })),
    finishImport: () => act(async () => held.import!.resolve({ added: [], failures: [] })),
  };
}

const nav = () => document.querySelector<HTMLElement>('nav[aria-label="Library"]')!;
const pane = () => screen.getByTestId("profile-pane");
const heading = () => pane().querySelector("h1");
const optionsButton = () => document.querySelector<HTMLButtonElement>('button[aria-label="Profile options"]')!;
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);
const dialog = () => screen.getByRole("alertdialog");
const button = (name: "Cancel" | "Delete") => within(dialog()).getByRole("button", { name });
const warning = () => document.getElementById(dialog().getAttribute("aria-describedby")!);

async function ask(name = "Survival") {
  await userEvent.click(await within(nav()).findByRole("button", { name }));
  await userEvent.click(optionsButton());
  await userEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Delete" }));
  return screen.findByRole("alertdialog", { name: `Delete ${name}?` });
}

async function confirm(name?: string) {
  await ask(name);
  await userEvent.click(button("Delete"));
}

describe("Deleting a profile with its data", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  it.each([
    [null, UNNUMBERED],
    [0, UNNUMBERED],
    [1, "Its 1 world and its packs are deleted too."],
    [3, "Its 3 worlds and its packs are deleted too."],
  ])("words the warning for %s worlds", (count, line) => {
    expect(deleteProfileWarning(count)).toBe(line);
  });

  it("describes the dialog with the number of its own profile's worlds, with Cancel focused", async () => {
    backend();
    render(<Library />);
    await ask();

    await vi.waitFor(() =>
      expect(dialog()).toHaveAccessibleDescription("Its 3 worlds and its packs are deleted too."),
    );
    expect(button("Cancel")).toHaveFocus();
    expect(button("Delete")).not.toHaveFocus();
  });

  it.each([
    ["while the worlds are read", () => new Promise(() => {})],
    ["when the worlds can't be read", () => Promise.reject("disk")],
  ])("gives no number %s", async (_, read) => {
    backend({ read });
    render(<Library />);
    await ask();

    expect(dialog()).toHaveAccessibleDescription(UNNUMBERED);
  });

  it("never shows another profile's number, or the one from before, while reading", async () => {
    let answer = true;
    backend({ read: (id) => (answer ? Promise.resolve(worlds(id === "p1" ? 3 : 1)) : new Promise(() => {})) });
    render(<Library />);
    await ask();
    await vi.waitFor(() => expect(warning()).toHaveTextContent("3 worlds"));
    await userEvent.click(button("Cancel"));
    answer = false;

    await ask();
    expect(warning()).toHaveTextContent(UNNUMBERED);
    await userEvent.click(button("Cancel"));
    await ask("Creative");
    expect(warning()).toHaveTextContent(UNNUMBERED);
  });

  it("gives no number while an import into the profile runs, then counts again", async () => {
    const counts = { p1: 3 };
    const app = backend({ counts });
    render(<Library />);
    await within(nav()).findByRole("button", { name: "Survival" });
    await userEvent.click(await within(pane()).findByRole("button", { name: "Import" }));

    await ask();
    expect(warning()).toHaveTextContent(UNNUMBERED);

    counts.p1 = 4;
    await app.finishImport();
    await vi.waitFor(() => expect(warning()).toHaveTextContent("4 worlds"));
  });

  it("deletes nothing on Cancel or Escape", async () => {
    backend();
    render(<Library />);
    await ask();
    await userEvent.click(button("Cancel"));
    await ask();
    await userEvent.keyboard("{Escape}");
    await ask();
    // Enter as the dialog opens presses Cancel.
    await userEvent.keyboard("{Enter}");

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(calls("profiles_delete")).toHaveLength(0);
    expect(optionsButton()).toHaveFocus();
  });

  it("asks for the data to be removed, once, and reads the list again", async () => {
    const app = backend();
    render(<Library />);
    await confirm();
    await userEvent.click(button("Delete"));

    expect(button("Delete")).toHaveAttribute("aria-busy", "true");
    expect(button("Delete").querySelector(".animate-spin")).not.toBeNull();
    expect(button("Cancel")).toBeDisabled();
    expect(calls("profiles_delete")).toEqual([["profiles_delete", { id: "p1", withData: true }]]);
    const reads = calls("profiles_list").length;

    await app.succeed("p1");

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(calls("profiles_list").length).toBeGreaterThan(reads);
    expect(within(nav()).queryByRole("button", { name: "Survival" })).toBeNull();
    expect(heading()).toHaveTextContent("Creative");
    expect(within(pane()).queryByRole("alert")).toBeNull();
  });

  it.each([
    ["folder_unwritable", "Couldn't delete the profile. Restart your Mac and try again."],
    ["no_space", "Not enough space to delete. Free some up and try again."],
    ["disk", "Couldn't delete the profile. Try again."],
  ])("keeps the profile with one line after a %s refusal, having read the list again", async (kind, line) => {
    const app = backend();
    render(<Library />);
    await confirm();
    const reads = calls("profiles_list").length;

    await app.fail(kind);

    await vi.waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(calls("profiles_list").length).toBeGreaterThan(reads);
    expect(within(pane()).getByRole("alert")).toHaveTextContent(line);
    expect(heading()).toHaveTextContent("Survival");
    await vi.waitFor(() => expect(optionsButton()).toHaveFocus());
  });

  it("says to stop the game after a playing refusal, with Delete off, until that game ends", async () => {
    const app = backend();
    render(<Library />);
    await confirm();

    await app.fail("playing");

    await vi.waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(within(pane()).getByRole("alert")).toHaveTextContent("Stop the game first.");
    const remove = () => within(screen.getByRole("menu")).getByRole("menuitem", { name: "Delete" });
    await userEvent.click(optionsButton());
    expect(remove()).toHaveAttribute("aria-disabled", "true");
    expect(remove()).toHaveAccessibleDescription("Stop the game first");
    await userEvent.keyboard("{Escape}");

    app.endGame();

    // The frame asks about another profile's game every two seconds.
    await vi.waitFor(() => expect(screen.queryByText("Stop the game first.")).toBeNull(), { timeout: 5_000 });
    await userEvent.click(optionsButton());
    expect(remove()).not.toHaveAttribute("aria-disabled");
    expect(remove()).not.toHaveAccessibleDescription();
  });

  it("takes an already deleted profile as deleted, with no line", async () => {
    const app = backend();
    render(<Library />);
    await confirm();

    await app.fail("unknown_profile", { gone: "p1" });

    await vi.waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(within(nav()).queryByRole("button", { name: "Survival" })).toBeNull();
    expect(heading()).toHaveTextContent("Creative");
    expect(within(pane()).queryByRole("alert")).toBeNull();
  });

  it("drops a slow first count that answers after Cancel and asking again", async () => {
    const answers: ((value: unknown) => void)[] = [];
    let held = false;
    backend({
      read: () => (held ? new Promise((resolve) => answers.push(resolve)) : Promise.resolve([])),
    });
    render(<Library />);
    await within(pane()).findByText("No worlds yet");
    held = true;
    await ask();
    await userEvent.click(button("Cancel"));
    await ask();

    await act(async () => answers[0]!(worlds(3)));

    expect(answers).toHaveLength(2);
    expect(warning()).toHaveTextContent(UNNUMBERED);
  });

  it("drops the failure line when Delete is chosen again", async () => {
    const app = backend();
    render(<Library />);
    await confirm();
    await app.fail("disk");
    await vi.waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(screen.getByText("Couldn't delete the profile. Try again.")).toBeVisible();

    await ask();

    expect(screen.queryByText("Couldn't delete the profile. Try again.")).toBeNull();
  });

  describe("when the list can't be read after it", () => {
    const retry = () => within(nav()).getByRole("button", { name: "Retry" });

    it("puts focus on Retry when the read has failed by the time the dialog closes", async () => {
      const app = backend();
      render(<Library />);
      await confirm();
      const failRead = app.holdListRead("dialog");
      await app.fail("disk");
      expect(dialog()).toBeVisible();

      await failRead();

      await vi.waitFor(() => expect(retry()).toHaveFocus());
    });

    it("puts focus on Retry when the read fails after the dialog has closed", async () => {
      const app = backend();
      render(<Library />);
      await confirm();
      const failRead = app.holdListRead("frame");
      await app.fail("disk");
      await vi.waitFor(() => expect(optionsButton()).toHaveFocus());

      await failRead();

      await vi.waitFor(() => expect(retry()).toHaveFocus());
    });

    it("puts focus on Retry after a delete that worked too", async () => {
      const app = backend();
      render(<Library />);
      await confirm();
      app.failLists();

      await app.succeed("p1");

      await vi.waitFor(() => expect(retry()).toHaveFocus());
    });
  });

  // jsdom lays nothing out, so both buttons stand for one point. A browser gives the second press there to whatever
  // is under it by then, with a click count of 2.
  it.each(["Delete", "Cancel"] as const)(
    "does not let %s take the second click of a double click on the menu's Delete",
    async (name) => {
      backend();
      render(<Library />);
      await ask();

      fireEvent.click(button(name), { detail: 2 });

      expect(dialog()).toBeVisible();
      expect(calls("profiles_delete")).toHaveLength(0);
    },
  );

  it.each([
    ["one click", (user: ReturnType<typeof userEvent.setup>) => user.click(button("Delete"))],
    ["a double click", (user: ReturnType<typeof userEvent.setup>) => user.dblClick(button("Delete"))],
    [
      "Enter",
      async (user: ReturnType<typeof userEvent.setup>) => {
        await user.tab();
        await user.keyboard("{Enter}");
      },
    ],
    [
      "Space",
      async (user: ReturnType<typeof userEvent.setup>) => {
        await user.tab();
        await user.keyboard(" ");
      },
    ],
  ])("makes one call for %s on the dialog's Delete", async (_, press) => {
    backend();
    render(<Library />);
    await ask();

    await press(userEvent.setup());

    expect(calls("profiles_delete")).toHaveLength(1);
  });

  it("says files are left, not that the profile is there, when a failed delete removed it", async () => {
    const app = backend();
    render(<Library />);
    await confirm("Creative");

    await app.fail("disk", { gone: "p2" });

    await vi.waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(within(nav()).queryByRole("button", { name: "Creative" })).toBeNull();
    expect(heading()).toHaveTextContent("Survival");
    expect(within(pane()).getByRole("alert")).toHaveTextContent("Couldn't remove all of Creative's files.");
    expect(within(pane()).getAllByRole("alert")).toHaveLength(1);
    await vi.waitFor(() =>
      expect(within(nav()).getByRole("button", { name: "Survival" })).toHaveFocus(),
    );
  });

  it("claims nothing about the profile when the list can't be read after a failure", async () => {
    const app = backend();
    render(<Library />);
    await confirm();
    app.failLists();

    await app.fail("disk");

    await vi.waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(screen.queryByText(/Couldn't delete the profile/)).toBeNull();
    expect(heading()).toBeNull();
  });

  // Asks about Creative while a duplicate of Survival runs, so the test can change the list under the dialog.
  async function askDuringCopy() {
    await userEvent.click(await within(nav()).findByRole("button", { name: "Survival" }));
    await userEvent.click(optionsButton());
    await userEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Duplicate" }));
    await userEvent.keyboard("{Escape}");
    await ask("Creative");
  }

  it("stays on its profile when the list changes and another bmac renames it", async () => {
    const app = backend();
    render(<Library />);
    await askDuringCopy();
    app.rename("p2", "Hardcore");

    await app.finishCopy();

    await vi.waitFor(() => expect(nav()).toHaveTextContent("Hardcore"));
    expect(screen.getByRole("alertdialog", { name: "Delete Creative?" })).toBeVisible();
    await userEvent.click(button("Delete"));
    expect(calls("profiles_delete")).toEqual([["profiles_delete", { id: "p2", withData: true }]]);
  });

  it("closes and deletes nothing when its profile goes away", async () => {
    const app = backend();
    render(<Library />);
    await askDuringCopy();
    app.drop("p2");

    await app.finishCopy();

    await vi.waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(calls("profiles_delete")).toHaveLength(0);
    await vi.waitFor(() => expect(nav().querySelector('[aria-current="page"]')).toHaveFocus());
  });

  it("stays open and busy when the list drops the profile while its delete runs", async () => {
    const app = backend();
    render(<Library />);
    await askDuringCopy();
    await userEvent.click(button("Delete"));
    app.drop("p2");

    await app.finishCopy();

    await vi.waitFor(() => expect(nav()).not.toHaveTextContent("Creative"));
    expect(button("Delete")).toHaveAttribute("aria-busy", "true");
    await app.succeed("p2");
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });
});
