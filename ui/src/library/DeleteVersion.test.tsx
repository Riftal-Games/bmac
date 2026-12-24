import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef } from "react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { GameCheck } from "../game/gameView";
import { PLAYING_POLL_MS } from "../game/useGameSession";
import { Library } from "./Library";
import { SettingsVersions } from "./SettingsVersions";
import { useDeleteVersion } from "./useDeleteVersion";
import { useImportVersion } from "./useImportVersion";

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
const MIDDLE = "1.21.72.01";
const OLDEST = "1.21.60.10";

const profiles = [
  { id: "p1", name: "Survival", version: MIDDLE },
  { id: "p2", name: "Creative builds", version: NEWEST },
];

function deferred() {
  let resolve!: () => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<void>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

// The installed list the commands share, so a delete shows in the list read after it, as with the real backend.
let installed: string[];
let listFails: boolean;
let listHangs: boolean;
let remote: string[];
let answer: ReturnType<typeof deferred>;
let game: unknown;

beforeAll(() => {
  Element.prototype.hasPointerCapture ??= () => false;
  Element.prototype.releasePointerCapture ??= () => {};
  Element.prototype.scrollIntoView ??= () => {};
});

beforeEach(() => {
  installed = [NEWEST, MIDDLE, OLDEST];
  listFails = false;
  listHangs = false;
  remote = [];
  answer = deferred();
  game = { state: "ready" };
  channels.length = 0;
  invoke.mockReset();
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case "app_version":
        return Promise.resolve("1.2.3");
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return Promise.resolve(profiles);
      case "versions_installed":
        if (listHangs) return new Promise(() => {});
        return listFails ? Promise.reject("disk") : Promise.resolve(installed.map((name) => ({ name })));
      case "versions_remote":
        return Promise.resolve(remote.map((name) => ({ name, code: 1, beta: false, runs_on_this_mac: true })));
      case "versions_delete":
        return answer.promise.then(() => {
          installed = installed.filter((name) => name !== args?.name);
        });
      case "versions_download":
        return new Promise(() => {});
      case "game_check":
        return Promise.resolve(game);
      default:
        return Promise.resolve([]);
    }
  });
});

const nav = () => screen.getByRole("navigation", { name: "Library" });
const sidebarItem = (name: string) => within(nav()).getByRole("button", { name });
const section = () => screen.getByRole("region", { name: "Game versions" });
const heading = () => screen.getByRole("heading", { level: 1, name: "Settings" });
const deleteButton = (version: string) => within(section()).getByRole("button", { name: `Delete ${version}` });
const rows = () => within(section()).getAllByRole("listitem").map((row) => row.textContent);
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);
const dialog = () => screen.queryByRole("alertdialog");

async function openSettings() {
  render(<Library />);
  await within(nav()).findByRole("button", { name: "Survival" });
  await userEvent.click(sidebarItem("Settings"));
}

async function confirmDelete(version: string) {
  await userEvent.click(deleteButton(version));
  await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete" }));
}

const succeed = () => act(async () => answer.resolve());
const fail = (kind: string) => act(async () => answer.reject(kind));

describe("Settings' game versions", () => {
  it("lists the installed versions newest first, under the bmac version", async () => {
    await openSettings();

    expect(rows()).toEqual([`${NEWEST}Delete`, `${MIDDLE}Delete`, `${OLDEST}Delete`]);
    expect(deleteButton(NEWEST)).not.toHaveAttribute("aria-disabled");
    expect(await screen.findByTestId("app-version")).toHaveTextContent("bmac 1.2.3");
  });

  it("shows the section with Import and no list with none installed", async () => {
    installed = [];
    await openSettings();

    expect(within(section()).getByRole("button", { name: "Import" })).toBeInTheDocument();
    expect(within(section()).queryByRole("list")).toBeNull();
  });

  it("says the list failed to load, and loads it again on Retry", async () => {
    listFails = true;
    await openSettings();
    expect(within(section()).getByRole("alert")).toHaveTextContent("Couldn't load versions");

    listFails = false;
    await userEvent.click(within(section()).getByRole("button", { name: "Retry" }));

    expect(rows()).toHaveLength(3);
    expect(heading()).toHaveFocus();
  });

  it("asks with no description, and raises no console warning for that", async () => {
    const warned = vi.spyOn(console, "warn");
    const errored = vi.spyOn(console, "error");
    await openSettings();

    await userEvent.click(deleteButton(MIDDLE));

    expect(screen.getByRole("alertdialog")).not.toHaveAttribute("aria-describedby");
    expect(warned).not.toHaveBeenCalled();
    expect(errored).not.toHaveBeenCalled();
    warned.mockRestore();
    errored.mockRestore();
  });

  it("asks first, and Cancel deletes nothing and returns focus to the row", async () => {
    await openSettings();
    await userEvent.click(deleteButton(MIDDLE));
    expect(screen.getByRole("alertdialog")).toHaveAccessibleName(`Delete ${MIDDLE}?`);

    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancel" }));

    expect(dialog()).toBeNull();
    expect(calls("versions_delete")).toHaveLength(0);
    await vi.waitFor(() => expect(deleteButton(MIDDLE)).toHaveFocus());
  });

  it("shows the row working, holds the rest off, and takes no second press", async () => {
    await openSettings();
    await confirmDelete(MIDDLE);

    expect(dialog()).toBeNull();
    const working = within(section()).getByRole("button", { name: `Deleting ${MIDDLE}` });
    expect(working).toHaveAttribute("aria-busy", "true");
    await vi.waitFor(() => expect(working).toHaveFocus());
    await userEvent.click(working);
    await userEvent.click(deleteButton(NEWEST));
    expect(dialog()).toBeNull();
    expect(deleteButton(NEWEST)).toHaveAttribute("aria-disabled", "true");
    expect(calls("versions_delete")).toEqual([["versions_delete", { name: MIDDLE }]]);
  });

  it("removes the row, moves focus to the next one and marks the profile Not downloaded", async () => {
    await openSettings();
    await confirmDelete(MIDDLE);
    await succeed();

    expect(rows()).toEqual([`${NEWEST}Delete`, `${OLDEST}Delete`]);
    expect(deleteButton(OLDEST)).toHaveFocus();
    expect(deleteButton(NEWEST)).not.toHaveAttribute("aria-disabled");
    expect(sidebarItem("Survival")).toHaveAccessibleDescription(`${MIDDLE} · Not downloaded`);

    await userEvent.click(sidebarItem("Survival"));
    const pane = screen.getByTestId("profile-pane");
    await vi.waitFor(() =>
      expect(within(pane).getByRole("button", { name: "Download" })).not.toHaveAttribute("aria-disabled"),
    );
  });

  it("moves focus to the row above after deleting the bottom one", async () => {
    await openSettings();
    await confirmDelete(OLDEST);
    await succeed();

    expect(deleteButton(MIDDLE)).toHaveFocus();
  });

  it("moves focus to the heading after the last row, and drops the list with it", async () => {
    installed = [MIDDLE];
    await openSettings();
    await confirmDelete(MIDDLE);
    await succeed();

    expect(within(section()).queryByRole("list")).toBeNull();
    expect(heading()).toHaveFocus();
  });

  it("keeps a delete running while Settings is left, and leaves focus alone when it ends elsewhere", async () => {
    await openSettings();
    await confirmDelete(MIDDLE);
    await userEvent.click(sidebarItem("Survival"));
    await userEvent.click(sidebarItem("Settings"));
    expect(within(section()).getByRole("button", { name: `Deleting ${MIDDLE}` })).toBeInTheDocument();

    await succeed();

    expect(rows()).toHaveLength(2);
    expect(sidebarItem("Settings")).toHaveFocus();
  });

  it("holds Download and Play off while a delete runs", async () => {
    installed = [MIDDLE, OLDEST];
    await openSettings();
    await confirmDelete(OLDEST);
    const pane = () => screen.getByTestId("profile-pane");

    await userEvent.click(sidebarItem("Creative builds"));
    const download = within(pane()).getByRole("button", { name: "Download" });
    expect(download).toHaveAttribute("aria-disabled", "true");
    expect(download).toHaveAccessibleDescription("Wait for the delete to finish");

    await userEvent.click(sidebarItem("Survival"));
    const play = within(pane()).getByRole("button", { name: "Play" });
    await vi.waitFor(() => expect(play).toHaveAccessibleDescription("Wait for the delete to finish"));

    await succeed();
    await vi.waitFor(() => expect(play).not.toHaveAttribute("aria-disabled"));
  });

  it("offers Download, not a busy button, after deleting a version downloaded in this session", async () => {
    installed = [MIDDLE];
    await openSettings();
    await userEvent.click(sidebarItem("Creative builds"));
    const pane = () => screen.getByTestId("profile-pane");
    const download = await within(pane()).findByRole("button", { name: "Download" });
    await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(download);
    installed = [NEWEST, MIDDLE];
    await act(async () => channels.at(-1)!.onmessage({ event: "finished" }));

    await userEvent.click(sidebarItem("Settings"));
    await confirmDelete(NEWEST);
    await succeed();
    await userEvent.click(sidebarItem("Creative builds"));

    const again = within(pane()).getByRole("button", { name: "Download" });
    await vi.waitFor(() => expect(again).not.toHaveAttribute("aria-disabled"));
    expect(again).not.toHaveAttribute("aria-busy");
  });

  it("turns Delete off while a download runs, saying why", async () => {
    installed = [MIDDLE];
    await openSettings();
    await userEvent.click(sidebarItem("Creative builds"));
    const download = await within(screen.getByTestId("profile-pane")).findByRole("button", { name: "Download" });
    await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(download);
    await userEvent.click(sidebarItem("Settings"));

    expect(deleteButton(MIDDLE)).toHaveAttribute("aria-disabled", "true");
    expect(deleteButton(MIDDLE)).toHaveAccessibleDescription("Wait for the download to finish");
    await userEvent.click(deleteButton(MIDDLE));
    expect(dialog()).toBeNull();

    installed = [NEWEST, MIDDLE];
    await act(async () => channels.at(-1)!.onmessage({ event: "finished" }));

    expect(rows()).toHaveLength(2);
    expect(deleteButton(MIDDLE)).not.toHaveAttribute("aria-disabled");
  });

  it("turns Delete off while a game runs", async () => {
    game = { state: "playing", profileId: "p1" };
    await openSettings();

    await vi.waitFor(() => expect(deleteButton(MIDDLE)).toHaveAccessibleDescription("Stop the game first"));
    expect(deleteButton(MIDDLE)).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(deleteButton(MIDDLE));
    expect(dialog()).toBeNull();
  });

  it("checks the game again when a delete is refused for one, and turns Delete off", async () => {
    await openSettings();
    await confirmDelete(MIDDLE);
    game = { state: "playing", profileId: "p1" };
    await fail("playing");

    await vi.waitFor(() => expect(deleteButton(MIDDLE)).toHaveAccessibleDescription("Stop the game first"));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(rows()).toHaveLength(3);
  });

  it.each([
    ["busy", "Busy right now. Try again in a moment."],
    ["folder_unwritable", `Couldn't delete ${MIDDLE}. Restart your Mac and try again.`],
    ["internal", `Couldn't delete ${MIDDLE}. Try again.`],
  ])("says so in one line when the delete fails with %s, keeping the row and its focus", async (kind, line) => {
    await openSettings();
    await confirmDelete(MIDDLE);
    await vi.waitFor(() =>
      expect(within(section()).getByRole("button", { name: `Deleting ${MIDDLE}` })).toHaveFocus(),
    );
    const reads = calls("versions_installed").length;
    await fail(kind);

    expect(screen.getByRole("alert")).toHaveTextContent(line);
    expect(rows()).toHaveLength(3);
    expect(deleteButton(MIDDLE)).toHaveFocus();
    expect(deleteButton(MIDDLE)).not.toHaveAttribute("aria-disabled");
    expect(calls("versions_installed")).toHaveLength(reads + 1);
  });

  it("keeps the line after a disk failure while the version is still listed", async () => {
    await openSettings();
    await confirmDelete(MIDDLE);
    await fail("disk");

    expect(rows()).toHaveLength(3);
    expect(screen.getByRole("alert")).toHaveTextContent(`Couldn't delete ${MIDDLE}.`);
  });

  it("says nothing after a disk failure that took the version off the list", async () => {
    await openSettings();
    await confirmDelete(MIDDLE);
    installed = [NEWEST, OLDEST];
    await fail("disk");

    expect(rows()).toHaveLength(2);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(deleteButton(OLDEST)).toHaveFocus();
  });

  it("drops the failure line when Delete is pressed on any version", async () => {
    await openSettings();
    await confirmDelete(MIDDLE);
    await fail("busy");
    expect(screen.getByRole("alert")).toBeInTheDocument();

    await userEvent.click(deleteButton(NEWEST));

    expect(screen.queryByRole("alert", { hidden: true })).toBeNull();
  });

  it("drops the failure line once Settings is left", async () => {
    await openSettings();
    await confirmDelete(MIDDLE);
    await fail("busy");

    await userEvent.click(sidebarItem("Survival"));
    await userEvent.click(sidebarItem("Settings"));

    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps the line of a delete that failed while Settings was away", async () => {
    await openSettings();
    await confirmDelete(MIDDLE);
    await userEvent.click(sidebarItem("Survival"));
    await fail("busy");

    await userEvent.click(sidebarItem("Settings"));

    expect(screen.getByRole("alert")).toHaveTextContent("Busy right now. Try again in a moment.");
  });

  it("drops the failure line once that version is downloaded again", async () => {
    await openSettings();
    await confirmDelete(NEWEST);
    await userEvent.click(sidebarItem("Creative builds"));
    installed = [MIDDLE, OLDEST];
    await fail("folder_unwritable");
    const pane = screen.getByTestId("profile-pane");
    const download = await within(pane).findByRole("button", { name: "Download" });
    await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(download);
    installed = [NEWEST, MIDDLE, OLDEST];
    await act(async () => channels.at(-1)!.onmessage({ event: "finished" }));

    await userEvent.click(sidebarItem("Settings"));

    expect(rows()).toHaveLength(3);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps the sidebar's profiles while Settings' Retry waits for the list", async () => {
    listFails = true;
    await openSettings();
    listHangs = true;

    await userEvent.click(within(section()).getByRole("button", { name: "Retry" }));

    expect(within(section()).getByRole("status", { name: "Loading versions" })).toBeInTheDocument();
    expect(sidebarItem("Survival")).toBeInTheDocument();
  });

  it("does not offer Create and download while a delete runs", async () => {
    installed = [OLDEST];
    remote = [NEWEST];
    await openSettings();
    await confirmDelete(OLDEST);

    await userEvent.click(sidebarItem("New profile"));
    const sheet = screen.getByRole("dialog");
    await userEvent.click(within(sheet).getByRole("combobox"));
    await userEvent.click(screen.getByRole("option", { name: NEWEST }));

    expect(within(sheet).getByText("Not downloaded")).toBeInTheDocument();
    expect(within(sheet).getByRole("button", { name: /^Create/ })).toHaveAccessibleName("Create");
  });

  it("drops a version that is already gone without a line", async () => {
    await openSettings();
    await confirmDelete(MIDDLE);
    installed = [NEWEST, OLDEST];
    await fail("unknown_version");

    expect(rows()).toHaveLength(2);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(deleteButton(OLDEST)).toHaveFocus();
  });

  describe("once the game ends", () => {
    afterEach(() => {
      vi.useRealTimers();
    });

    it("drops both the reason and the refused delete's line", async () => {
      vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
      await openSettings();
      await confirmDelete(MIDDLE);
      game = { state: "playing", profileId: "p1" };
      await fail("playing");
      await vi.waitFor(() => expect(deleteButton(MIDDLE)).toHaveAttribute("aria-disabled", "true"));
      await vi.waitFor(() => expect(vi.getTimerCount()).toBe(1));

      game = { state: "ready" };
      await act(async () => vi.advanceTimersByTime(PLAYING_POLL_MS));

      await vi.waitFor(() => expect(deleteButton(MIDDLE)).not.toHaveAttribute("aria-disabled"));
      expect(screen.queryByText(/Stop the game first/)).toBeNull();
    });
  });
});

// The frame can't open the dialog and then change what is under it at will, so these drive the list by hand.
function Versions({ names, off }: { names: string[]; off: string | null }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const check = useRef<GameCheck>({ status: "loading", profileId: null });
  const installedList = { status: "ready" as const, value: names };
  const deletion = useDeleteVersion(installedList, () => {}, () => {}, true, null);
  const importing = useImportVersion(installedList, () => {}, true, () => {}, { signedOut: false, open: true });
  return (
    <>
      <h1 ref={headingRef} tabIndex={-1}>
        Settings
      </h1>
      <SettingsVersions
        installed={installedList}
        onRetry={() => {}}
        deletion={deletion}
        off={off}
        check={check}
        importing={importing}
        importOff={null}
        apksOff={null}
        play={null}
        retrying={false}
        retryPressed={false}
        onRetryShown={() => {}}
        onReview={() => {}}
        onRetrySetup={() => {}}
        headingRef={headingRef}
      />
    </>
  );
}

describe("the open delete dialog", () => {
  it("closes when its version leaves the list, moving focus to the heading", async () => {
    const view = render(<Versions names={[NEWEST, MIDDLE]} off={null} />);
    await userEvent.click(deleteButton(MIDDLE));

    view.rerender(<Versions names={[NEWEST]} off={null} />);

    expect(dialog()).toBeNull();
    await vi.waitFor(() => expect(heading()).toHaveFocus());
  });

  it.each(["Stop the game first", "Wait for the download to finish"])(
    "greys Delete and ignores it once it says %s",
    async (reason) => {
      const view = render(<Versions names={[MIDDLE]} off={null} />);
      await userEvent.click(deleteButton(MIDDLE));

      view.rerender(<Versions names={[MIDDLE]} off={reason} />);
      const confirm = within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete" });
      expect(confirm).toHaveAttribute("aria-disabled", "true");
      await userEvent.click(confirm);

      expect(dialog()).not.toBeNull();
      expect(calls("versions_delete")).toHaveLength(0);
    },
  );
});
