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

const source: Profile = { id: "p1", name: "Survival", version: "1.21.72.01" };
const other: Profile = { id: "p2", name: "Creative", version: "1.21.72.01" };
const copy: Profile = { id: "p3", name: "Survival copy", version: "1.21.72.01" };

const third: Profile = { id: "p4", name: "Hardcore", version: "1.21.72.01" };

type Copying = {
  finish: () => Promise<void>;
  fail: (kind: string) => Promise<void>;
  /** What the game check answers from now on, as when bmac in a terminal starts or stops a game. */
  answer: (state: object) => void;
};

// The duplicate stays unanswered until the test settles it, as a large copy does.
function backend(start: Profile[] = [source, other]) {
  let store = start;
  let checked: object = { state: "ready" };
  let settle: { resolve: (made: Profile) => void; reject: (kind: string) => void } | null = null;
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return Promise.resolve(store);
      case "profiles_duplicate":
        return new Promise((resolve, reject) => {
          settle = { resolve, reject };
        });
      case "profiles_delete":
        store = store.filter((profile) => profile.id !== args?.id);
        return Promise.resolve(null);
      case "versions_installed":
        return Promise.resolve([{ name: "1.21.72.01" }]);
      case "versions_remote":
        return Promise.resolve([]);
      case "app_version":
        return Promise.resolve("0.0.0");
      case "content_worlds":
        return Promise.resolve([]);
      case "game_check":
        return Promise.resolve(checked);
      case "game_launch":
        return new Promise(() => {});
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
  const copying: Copying = {
    answer: (state) => {
      checked = state;
    },
    finish: () =>
      act(async () => {
        store = [...store, copy];
        settle!.resolve(copy);
      }),
    fail: (kind) =>
      act(async () => {
        if (kind === "unknown_profile") store = store.filter((profile) => profile.id !== source.id);
        settle!.reject(kind);
      }),
  };
  return copying;
}

const nav = () => document.querySelector<HTMLElement>('nav[aria-label="Library"]')!;
const pane = () => screen.getByTestId("profile-pane");
const heading = () => pane().querySelector("h1");
const optionsButton = () => document.querySelector<HTMLButtonElement>('button[aria-label="Profile options"]')!;
const profileButton = (name: string) => within(nav()).queryByRole("button", { name });
const play = () => within(pane()).getByRole("button", { name: "Play" });
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);
const duplicateItem = () => within(screen.getByRole("menu")).getByRole("menuitem", { name: "Duplicate" });

async function openMenu() {
  await within(nav()).findByRole("button", { name: "Survival" });
  await userEvent.click(optionsButton());
  return screen.findByRole("menu");
}

async function duplicate() {
  await openMenu();
  await userEvent.click(duplicateItem());
}

async function ready() {
  await within(nav()).findByRole("button", { name: "Survival" });
  await vi.waitFor(() => expect(play()).not.toHaveAttribute("aria-disabled"));
}

describe("Duplicating a profile", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  it("sits between Rename and Delete and calls at once, with no dialog", async () => {
    backend();
    render(<Library />);
    const menu = await openMenu();

    const labels = within(menu).getAllByRole("menuitem").map((item) => item.textContent);
    expect(labels.indexOf("Duplicate")).toBeGreaterThan(labels.indexOf("Rename"));
    expect(labels.indexOf("Duplicate")).toBeLessThan(labels.indexOf("Delete"));
    await userEvent.click(duplicateItem());

    expect(calls("profiles_duplicate")).toEqual([["profiles_duplicate", { id: "p1" }]]);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("spins in the item only while the copy runs", async () => {
    const copying = backend();
    render(<Library />);
    await openMenu();
    expect(duplicateItem().querySelector(".animate-spin")).toBeNull();

    await userEvent.click(duplicateItem());
    expect(duplicateItem().querySelector(".animate-spin")).not.toBeNull();

    await copying.fail("changed");
    await openMenu();
    expect(duplicateItem().querySelector(".animate-spin")).toBeNull();
  });

  it("turns Delete off for the profile being copied, and only for it, until the copy ends", async () => {
    const copying = backend();
    render(<Library />);
    await duplicate();
    const remove = () => within(screen.getByRole("menu")).getByRole("menuitem", { name: "Delete" });

    expect(remove()).toHaveAttribute("aria-disabled", "true");
    expect(remove()).toHaveAccessibleDescription("Wait for the duplicate to finish");
    await userEvent.click(remove());
    expect(screen.queryByRole("alertdialog")).toBeNull();

    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(nav()).getByRole("button", { name: "Creative" }));
    await openMenu();
    expect(remove()).not.toHaveAttribute("aria-disabled");

    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(nav()).getByRole("button", { name: "Survival" }));
    await copying.fail("changed");
    await openMenu();
    expect(remove()).not.toHaveAttribute("aria-disabled");
  });

  it("keeps the reason Play was already off for while the copy runs", async () => {
    const copying = backend();
    copying.answer({ state: "no_recipe" });
    render(<Library />);
    await within(nav()).findByRole("button", { name: "Survival" });
    await vi.waitFor(() => expect(play()).toHaveAccessibleDescription("This version can't be played yet"));

    await duplicate();
    await userEvent.keyboard("{Escape}");

    expect(play()).toHaveAccessibleDescription("This version can't be played yet");
  });

  it("duplicates again after a failure, clearing the old line as it starts", async () => {
    const copying = backend();
    render(<Library />);
    await duplicate();
    await copying.fail("no_space");
    expect(within(pane()).getByRole("alert")).toBeVisible();

    await duplicate();

    expect(calls("profiles_duplicate")).toHaveLength(2);
    expect(screen.queryByText(/Not enough space/)).toBeNull();
    await copying.finish();
    await vi.waitFor(() => expect(heading()).toHaveTextContent("Survival copy"));
  });

  it("shows a late failure on its source only", async () => {
    const copying = backend();
    render(<Library />);
    await duplicate();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(nav()).getByRole("button", { name: "Creative" }));

    await copying.fail("changed");

    expect(within(pane()).queryByRole("alert")).toBeNull();
    expect(profileButton("Creative")).toHaveAttribute("aria-current", "page");
    await userEvent.click(within(nav()).getByRole("button", { name: "Survival" }));
    expect(within(pane()).getByRole("alert")).toHaveTextContent("Couldn't duplicate the profile. Try again.");
  });

  it("checks the game after a refusal for a running one, and drops the line once it stops", async () => {
    const copying = backend();
    render(<Library />);
    await ready();
    await duplicate();
    copying.answer({ state: "playing", profileId: "p2" });

    await copying.fail("playing");

    expect(within(pane()).getByRole("alert")).toHaveTextContent("Stop the game first.");
    await vi.waitFor(() => expect(play()).toHaveAccessibleDescription("Minecraft is already running"));
    await openMenu();
    expect(duplicateItem()).toHaveAccessibleDescription("Stop the game first");
    await userEvent.keyboard("{Escape}");
    expect(within(pane()).getByRole("alert")).toHaveTextContent("Stop the game first.");

    copying.answer({ state: "ready" });
    await vi.waitFor(() => expect(within(pane()).queryByRole("alert")).toBeNull(), { timeout: 4000 });
    expect(play()).not.toHaveAttribute("aria-disabled");
  });

  it("does not move a player off their profile when the source turns out to be gone", async () => {
    const copying = backend([source, other, third]);
    render(<Library />);
    await duplicate();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(nav()).getByRole("button", { name: "Hardcore" }));

    await copying.fail("unknown_profile");

    await vi.waitFor(() => expect(profileButton("Survival")).toBeNull());
    expect(profileButton("Hardcore")).toHaveAttribute("aria-current", "page");
    expect(profileButton("Hardcore")).toHaveFocus();
  });

  it("shows the item busy while the copy runs and calls only once, from the keyboard too", async () => {
    backend();
    render(<Library />);
    await ready();
    optionsButton().focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("menu");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    expect(duplicateItem()).toHaveFocus();

    await userEvent.keyboard("{Enter}");
    expect(duplicateItem()).toHaveAttribute("aria-busy", "true");
    expect(duplicateItem()).toHaveAttribute("aria-disabled", "true");
    expect(duplicateItem()).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await userEvent.click(duplicateItem());

    // Reopened, and from another profile, it is still busy.
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(nav()).getByRole("button", { name: "Creative" }));
    await openMenu();
    expect(duplicateItem()).toHaveAttribute("aria-busy", "true");
    await userEvent.click(duplicateItem());
    expect(calls("profiles_duplicate")).toHaveLength(1);
  });

  it("selects the copy and puts focus on its options button, with the menu closed", async () => {
    const copying = backend();
    render(<Library />);
    await duplicate();

    await copying.finish();

    await vi.waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(profileButton("Survival copy")).toHaveAttribute("aria-current", "page");
    expect(heading()).toHaveTextContent("Survival copy");
    await vi.waitFor(() => expect(optionsButton()).toHaveFocus());
  });

  it("keeps Play off in every profile while the copy runs, saying why", async () => {
    const copying = backend();
    render(<Library />);
    await ready();
    await duplicate();
    await userEvent.keyboard("{Escape}");

    for (const name of ["Survival", "Creative"]) {
      await userEvent.click(within(nav()).getByRole("button", { name }));
      expect(play()).toHaveAttribute("aria-disabled", "true");
      expect(play()).toHaveAccessibleDescription("Wait for the duplicate to finish");
      await userEvent.click(play());
      expect(await screen.findByRole("tooltip")).toHaveTextContent("Wait for the duplicate to finish");
    }
    expect(calls("game_launch")).toHaveLength(0);

    await copying.finish();
    await vi.waitFor(() => expect(play()).not.toHaveAttribute("aria-disabled"));
    expect(screen.getByTestId("download-announcer")).not.toHaveTextContent("Wait");
  });

  it("leaves a player who moved to another profile there, with the copy in the sidebar", async () => {
    const copying = backend();
    render(<Library />);
    await duplicate();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(nav()).getByRole("button", { name: "Creative" }));

    await copying.finish();

    expect(profileButton("Survival copy")).not.toBeNull();
    expect(profileButton("Creative")).toHaveAttribute("aria-current", "page");
    expect(profileButton("Creative")).toHaveFocus();
  });

  it("leaves an open sheet and its profile alone when the copy appears", async () => {
    const copying = backend();
    render(<Library />);
    await duplicate();
    await userEvent.keyboard("{Escape}");
    await openMenu();
    await userEvent.click(within(screen.getByRole("menu")).getByRole("menuitem", { name: "Rename" }));
    const sheet = await screen.findByRole("dialog", { name: "Rename profile" });

    await copying.finish();

    expect(within(sheet).getByRole("textbox", { name: "Name" })).toHaveFocus();
    expect(heading()).toHaveTextContent("Survival");
    expect(heading()).not.toHaveTextContent("copy");
    await userEvent.keyboard("{Escape}");
    expect(optionsButton()).toHaveFocus();
    expect(profileButton("Survival copy")).not.toBeNull();
  });

  it("is off while another profile's game runs, saying why", async () => {
    backend();
    render(<Library />);
    await ready();
    await userEvent.click(play());
    act(() => channels.at(-1)!.onmessage({ event: "started" }));
    await within(pane()).findByRole("button", { name: "Stop" });
    await userEvent.click(within(nav()).getByRole("button", { name: "Creative" }));

    await openMenu();

    expect(duplicateItem()).toHaveAttribute("aria-disabled", "true");
    expect(duplicateItem()).toHaveAccessibleDescription("Stop the game first");
    await userEvent.click(duplicateItem());
    expect(calls("profiles_duplicate")).toHaveLength(0);
  });

  it.each([
    ["no_space", "Not enough space to duplicate. Free some up and try again."],
    ["uncopyable", "This profile has a link or special file. Remove it, then try again."],
    ["changed", "Couldn't duplicate the profile. Try again."],
    ["disk", "Couldn't duplicate the profile. Try again."],
    ["folder_unwritable", "Couldn't duplicate the profile. Restart your Mac and try again."],
  ])("shows one line in the header when it fails with %s", async (kind, line) => {
    const copying = backend();
    render(<Library />);
    await duplicate();

    await copying.fail(kind);

    await vi.waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(within(pane()).getByRole("alert")).toHaveTextContent(line);
    expect(within(pane()).getAllByRole("alert")).toHaveLength(1);
    await vi.waitFor(() => expect(optionsButton()).toHaveFocus());
    await openMenu();
    expect(duplicateItem()).not.toHaveAttribute("aria-disabled");
  });

  it("drops a source that is already gone, with no line", async () => {
    const copying = backend();
    render(<Library />);
    await duplicate();

    await copying.fail("unknown_profile");

    await vi.waitFor(() => expect(profileButton("Survival")).toBeNull());
    expect(profileButton("Creative")).toHaveAttribute("aria-current", "page");
    await vi.waitFor(() => expect(profileButton("Creative")).toHaveFocus());
    expect(within(pane()).queryByRole("alert")).toBeNull();
  });
});
