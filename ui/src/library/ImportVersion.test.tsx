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

const OLD = "1.21.60.10";
const IMPORTED = "1.21.72.01";

const profiles = [
  { id: "p1", name: "Survival", version: IMPORTED },
  { id: "p2", name: "Creative builds", version: OLD },
];

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

let installed: string[];
let answer: ReturnType<typeof deferred<{ name: string } | null>>;
let deletion: ReturnType<typeof deferred<null>>;
// While set, the installed list is answered only once it resolves.
let listHeld: ReturnType<typeof deferred<void>> | null;

beforeAll(() => {
  Element.prototype.hasPointerCapture ??= () => false;
  Element.prototype.releasePointerCapture ??= () => {};
  Element.prototype.scrollIntoView ??= () => {};
});

beforeEach(() => {
  installed = [OLD];
  answer = deferred();
  deletion = deferred();
  listHeld = null;
  channels.length = 0;
  invoke.mockReset();
  invoke.mockImplementation((command: string) => {
    switch (command) {
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return Promise.resolve(profiles);
      case "versions_installed":
        return Promise.resolve(listHeld?.promise).then(() => installed.map((name) => ({ name })));
      case "versions_remote":
        return Promise.resolve([{ name: "1.21.80.03", code: 1, beta: false, runs_on_this_mac: true }]);
      case "versions_import":
        return answer.promise.then((imported) => {
          if (imported) installed = [imported.name, ...installed];
          return imported;
        });
      case "versions_delete":
        return deletion.promise;
      case "versions_download":
        return new Promise(() => {});
      case "game_check":
        return Promise.resolve({ state: "ready" });
      default:
        return Promise.resolve([]);
    }
  });
});

const nav = () => screen.getByRole("navigation", { name: "Library" });
const sidebarItem = (name: string) => within(nav()).getByRole("button", { name });
const section = () => screen.getByRole("region", { name: "Game versions" });
const importButton = () => within(section()).getByRole("button", { name: /^Import(ing)?$/ });
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);
const mainButton = () => screen.getByTestId("profile-pane").querySelector<HTMLElement>("[data-main-action]")!;
const listed = () => within(section()).queryAllByRole("listitem").map((row) => row.textContent);

async function openSettings() {
  render(<Library />);
  await within(nav()).findByRole("button", { name: "Survival" });
  await userEvent.click(sidebarItem("Settings"));
}

const succeed = () => act(async () => answer.resolve({ name: IMPORTED }));
const cancel = () => act(async () => answer.resolve(null));
const fail = (kind: string) => act(async () => answer.reject(kind));
const landList = () => act(async () => listHeld!.resolve());
const deleteOld = () => within(section()).getByRole("button", { name: `Delete ${OLD}` });
const confirmDelete = () =>
  userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete" }));

describe("importing a game version", () => {
  it("imports with none installed and lists the version", async () => {
    installed = [];
    await openSettings();
    expect(listed()).toEqual([]);

    await userEvent.click(importButton());
    await succeed();

    expect(listed()).toEqual([`${IMPORTED}Delete`]);
    expect(importButton()).toHaveAccessibleName("Import");
    expect(importButton()).toHaveFocus();
  });

  it("says it works, takes one press, and keeps Delete off with the reason", async () => {
    await openSettings();
    await userEvent.dblClick(importButton());

    expect(importButton()).toHaveAccessibleName("Importing");
    expect(importButton()).toHaveAttribute("aria-busy", "true");
    const remove = within(section()).getByRole("button", { name: `Delete ${OLD}` });
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(remove).toHaveAccessibleDescription("Wait for the import to finish");
    await userEvent.click(importButton());
    expect(calls("versions_import")).toHaveLength(1);

    await cancel();
    expect(remove).not.toHaveAttribute("aria-disabled");
  });

  it("changes nothing when the panel is cancelled", async () => {
    await openSettings();
    await userEvent.click(importButton());
    const reads = calls("versions_installed").length;
    await cancel();

    expect(importButton()).toHaveAccessibleName("Import");
    expect(importButton()).toHaveFocus();
    expect(within(section()).queryByRole("alert")).toBeNull();
    expect(listed()).toEqual([`${OLD}Delete`]);
    expect(calls("versions_installed")).toHaveLength(reads);

    answer = deferred();
    await userEvent.click(importButton());
    expect(calls("versions_import")).toHaveLength(2);
  });

  it("stays busy until the new installed list has landed", async () => {
    await openSettings();
    await userEvent.click(importButton());
    listHeld = deferred();
    await succeed();

    expect(importButton()).toHaveAccessibleName("Importing");
    expect(listed()).toEqual([`${OLD}Delete`]);

    await landList();
    expect(importButton()).toHaveAccessibleName("Import");
    expect(listed()).toEqual([`${IMPORTED}Delete`, `${OLD}Delete`]);
  });

  it("shows the failure line only once the button is ready again", async () => {
    await openSettings();
    await userEvent.click(importButton());
    listHeld = deferred();
    await fail("changed");

    expect(importButton()).toHaveAccessibleName("Importing");
    expect(within(section()).queryByRole("alert")).toBeNull();

    await landList();
    expect(importButton()).toHaveAccessibleName("Import");
    expect(within(section()).getByRole("alert")).toBeInTheDocument();
  });

  it("keeps a failure that Settings was left on before it could be shown", async () => {
    await openSettings();
    await userEvent.click(importButton());
    listHeld = deferred();
    await fail("changed");
    await userEvent.click(sidebarItem("Survival"));
    await landList();

    await userEvent.click(sidebarItem("Settings"));
    expect(within(section()).getByRole("alert")).toBeInTheDocument();
  });

  it("leaves focus where the player moved it when the import ends", async () => {
    await openSettings();
    await userEvent.click(importButton());
    act(() => sidebarItem("Survival").focus());
    await succeed();

    expect(importButton()).toHaveAccessibleName("Import");
    expect(sidebarItem("Survival")).toHaveFocus();
  });

  it("focuses Import without scrolling when the import ends with focus on nothing", async () => {
    await openSettings();
    await userEvent.click(importButton());
    const button = importButton();
    act(() => button.blur());
    expect(document.body).toHaveFocus();
    const focus = vi.spyOn(button, "focus");
    await succeed();

    expect(button).toHaveFocus();
    expect(focus.mock.calls).toEqual([[{ preventScroll: true }]]);
  });

  it("drops the import's failure line when a version's Delete is pressed", async () => {
    await openSettings();
    await userEvent.click(importButton());
    await fail("already_installed");

    await userEvent.click(deleteOld());
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancel" }));

    expect(within(section()).queryByRole("alert")).toBeNull();
  });

  it("drops a delete's failure line when Import is pressed", async () => {
    await openSettings();
    await userEvent.click(deleteOld());
    await confirmDelete();
    await act(async () => deletion.reject("folder_unwritable"));
    expect(screen.getByRole("alert")).toHaveTextContent(`Couldn't delete ${OLD}`);

    await userEvent.click(importButton());

    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("says a reason that holds Delete and Import off only once", async () => {
    await openSettings();
    await userEvent.click(sidebarItem("Survival"));
    await userEvent.click(mainButton());
    await userEvent.click(sidebarItem("Settings"));

    expect(within(section()).getAllByText("Wait for the download to finish")).toHaveLength(1);
    expect(deleteOld()).toHaveAccessibleDescription("Wait for the download to finish");
  });

  it("holds Download off while it runs, then shows the profile's version as downloaded", async () => {
    await openSettings();
    await userEvent.click(importButton());
    await userEvent.click(sidebarItem("Survival"));

    expect(mainButton()).toHaveTextContent("Download");
    expect(mainButton()).toHaveAttribute("aria-disabled", "true");
    expect(mainButton()).toHaveAccessibleDescription("Wait for the import to finish");
    await userEvent.click(mainButton());
    expect(calls("versions_download")).toHaveLength(0);

    await succeed();

    await vi.waitFor(() => expect(mainButton()).toHaveTextContent("Play"));
    expect(sidebarItem("Survival")).toHaveAccessibleDescription(IMPORTED);
    await userEvent.click(screen.getByRole("combobox", { name: `Version ${IMPORTED}` }));
    const group = screen.getByRole("group", { name: "Installed" });
    expect(within(group).getByRole("option", { name: IMPORTED })).toBeInTheDocument();
  });

  it("does not offer Create and download while it runs", async () => {
    installed = [];
    await openSettings();
    await userEvent.click(importButton());
    await userEvent.click(sidebarItem("New profile"));

    expect(screen.queryByRole("button", { name: /download/i })).toBeNull();
  });

  it("is still running after Settings is left and opened again", async () => {
    await openSettings();
    await userEvent.click(importButton());
    await userEvent.click(sidebarItem("Creative builds"));
    await userEvent.click(sidebarItem("Settings"));

    expect(importButton()).toHaveAccessibleName("Importing");
    await userEvent.click(importButton());
    expect(calls("versions_import")).toHaveLength(1);
  });

  it("keeps a failure that happened away from Settings, and drops it once it has been left", async () => {
    await openSettings();
    await userEvent.click(importButton());
    await userEvent.click(sidebarItem("Survival"));
    await fail("changed");

    await userEvent.click(sidebarItem("Settings"));
    expect(within(section()).getByRole("alert")).toHaveTextContent("The folder changed during the import. Try again.");

    await userEvent.click(sidebarItem("Survival"));
    await userEvent.click(sidebarItem("Settings"));
    expect(within(section()).queryByRole("alert")).toBeNull();
  });

  it.each([
    ["not_a_version", "Choose a Minecraft version folder."],
    ["already_installed", "That version is already installed. Choose another folder."],
    ["busy", "Busy right now. Try again in a moment."],
    ["no_space", "Not enough disk space. Free some up and try again."],
    ["folder_unwritable", "Couldn't save the version. Restart your Mac and try again."],
    ["disk", "Couldn't read that folder. Check that you can open it, then try again."],
    ["changed", "The folder changed during the import. Try again."],
    ["uncopyable", "Couldn't copy that folder. Get a fresh copy of the version."],
    ["too_large", "That folder is too large. Remove extra files from it, then try again."],
    ["own_folder", "Choose a folder outside bmac's own data."],
    ["something else", "Couldn't import that folder. Try again."],
  ])("says what to do after %s, and imports again on the next press", async (kind, line) => {
    await openSettings();
    await userEvent.click(importButton());
    await fail(kind);

    expect(within(section()).getByRole("alert").textContent).toBe(line);
    expect(importButton()).not.toHaveAttribute("aria-disabled");
    expect(importButton()).toHaveFocus();

    answer = deferred();
    await userEvent.click(importButton());
    expect(within(section()).queryByRole("alert")).toBeNull();
    expect(calls("versions_import")).toHaveLength(2);
  });

  it("is off while a download runs, and comes back when it ends", async () => {
    await openSettings();
    await userEvent.click(sidebarItem("Survival"));
    await userEvent.click(mainButton());
    await userEvent.click(sidebarItem("Settings"));

    expect(importButton()).toHaveAttribute("aria-disabled", "true");
    expect(importButton()).toHaveAccessibleDescription("Wait for the download to finish");
    await userEvent.click(importButton());
    expect(calls("versions_import")).toHaveLength(0);

    await act(async () => channels[0]!.onmessage({ event: "cancelled" }));
    expect(importButton()).not.toHaveAttribute("aria-disabled");
  });

  it("is off while a delete runs, and comes back when it ends", async () => {
    await openSettings();
    await userEvent.click(within(section()).getByRole("button", { name: `Delete ${OLD}` }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete" }));

    expect(importButton()).toHaveAttribute("aria-disabled", "true");
    expect(importButton()).toHaveAccessibleDescription("Wait for the delete to finish");
    await userEvent.click(importButton());
    expect(calls("versions_import")).toHaveLength(0);

    await act(async () => deletion.resolve(null));
    expect(importButton()).not.toHaveAttribute("aria-disabled");
  });
});
