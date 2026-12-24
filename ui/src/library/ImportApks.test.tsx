import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Library } from "./Library";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
  Channel: class {
    onmessage: (message: unknown) => void = () => {};
  },
}));

const OLD = "1.21.60.10";
const IMPORTED = "1.21.72.01";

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
let account: object;
// An error kind makes reading the terms fail.
let terms: object | string;
let apks: ReturnType<typeof deferred<{ name: string } | null>>;
let folder: ReturnType<typeof deferred<{ name: string } | null>>;
// While set, these calls are answered only once they resolve.
let setupHeld: ReturnType<typeof deferred<object>> | null;
let listHeld: ReturnType<typeof deferred<void>> | null;
let signOutHeld: ReturnType<typeof deferred<void>> | null;
// While set, a sign-in never ends.
let signInHeld: boolean;

beforeAll(() => {
  Element.prototype.hasPointerCapture ??= () => false;
  Element.prototype.releasePointerCapture ??= () => {};
  Element.prototype.scrollIntoView ??= () => {};
});

beforeEach(() => {
  installed = [OLD];
  account = { state: "signed_in", email: "player@example.com" };
  terms = { state: "not_required" };
  apks = deferred();
  folder = deferred();
  setupHeld = null;
  listHeld = null;
  signOutHeld = null;
  signInHeld = false;
  invoke.mockReset();
  invoke.mockImplementation((command: string) => {
    switch (command) {
      case "google_status":
        return Promise.resolve(account);
      case "google_setup":
        if (setupHeld) return setupHeld.promise;
        return typeof terms === "string" ? Promise.reject(terms) : Promise.resolve(terms);
      case "google_accept_terms":
        terms = { state: "not_required" };
        return Promise.resolve("accepted");
      case "google_sign_out":
        return Promise.resolve(signOutHeld?.promise).then(() => (account = { state: "signed_out" }));
      case "google_sign_in":
        if (signInHeld) return new Promise(() => {});
        account = { state: "signed_in", email: "player@example.com" };
        return Promise.resolve(account);
      case "profiles_list":
        return Promise.resolve([{ id: "p1", name: "Survival", version: IMPORTED }]);
      case "versions_installed":
        return Promise.resolve(listHeld?.promise).then(() => installed.map((name) => ({ name })));
      case "versions_import_apks":
        return apks.promise.then((imported) => {
          if (imported) installed = [imported.name, ...installed];
          return imported;
        });
      case "versions_import":
        return folder.promise;
      case "game_check":
        return Promise.resolve({ state: "ready" });
      default:
        return Promise.resolve([]);
    }
  });
});

const nav = () => screen.getByRole("navigation", { name: "Library" });
const section = () => screen.getByRole("region", { name: "Game versions" });
const importButton = () => within(section()).getByRole("button", { name: /^Import(ing)?$/ });
const item = (name: string) => screen.getByRole("menuitem", { name });
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);

async function openSettings() {
  render(<Library />);
  await within(nav()).findByRole("button", { name: "Survival" });
  // Terms waiting to be accepted open their screen by themselves, over everything else.
  if (typeof terms === "object" && "content" in terms) {
    await screen.findByRole("dialog");
    await userEvent.keyboard("{Escape}");
    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  }
  await userEvent.click(within(nav()).getByRole("button", { name: "Settings" }));
}

const WAITING = { state: "required", content: "Made-up terms" };
const TERMS_LINE = "Accept Google Play's terms to import";

async function signOut() {
  await userEvent.click(screen.getByRole("button", { name: "Account" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Sign out" }));
  await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Sign out" }));
  await vi.waitFor(() => expect(within(nav()).getByRole("button", { name: "Sign in" })).toBeInTheDocument());
}

async function choose(name: "APK files" | "Version folder") {
  await userEvent.click(importButton());
  await userEvent.click(item(name));
}

const failApks = (kind: string, file: string | null = null) => act(async () => apks.reject({ kind, file }));

describe("the Import menu", () => {
  it("offers both sources by mouse, and gives the button focus back on Escape", async () => {
    await openSettings();
    await userEvent.click(importButton());

    expect(screen.getAllByRole("menuitem").map((each) => each.textContent)).toEqual(["Version folder", "APK files"]);
    await userEvent.keyboard("{Escape}");

    expect(screen.queryByRole("menu")).toBeNull();
    await vi.waitFor(() => expect(importButton()).toHaveFocus());
    expect(calls("versions_import")).toHaveLength(0);
    expect(calls("versions_import_apks")).toHaveLength(0);
  });

  it.each([
    ["{Enter}", "", "versions_import"],
    [" ", "{ArrowDown}", "versions_import_apks"],
  ])("is used by keyboard, opening with %s", async (open, move, command) => {
    await openSettings();
    act(() => importButton().focus());
    await userEvent.keyboard(open);
    await vi.waitFor(() => expect(item("Version folder")).toHaveFocus());
    if (move) await userEvent.keyboard(move);
    await userEvent.keyboard("{Enter}");

    expect(calls(command)).toHaveLength(1);
    expect(screen.queryByRole("menu")).toBeNull();
    expect(importButton()).toHaveAccessibleName("Importing");
    await vi.waitFor(() => expect(importButton()).toHaveFocus());
  });

  it("asks to finish signing in while a sign-in runs, and leaves the profile alone", async () => {
    account = { state: "signed_out" };
    await openSettings();
    signInHeld = true;
    await userEvent.click(within(nav()).getByRole("button", { name: "Sign in" }));
    await userEvent.click(importButton());

    expect(item("APK files")).toHaveAccessibleDescription("Finish signing in to Google to import.");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(nav()).getByRole("button", { name: "Survival" }));
    expect(screen.getByTestId("profile-pane")).not.toHaveTextContent("to import");
  });

  it("reaches the off APK item by keyboard, where it does nothing", async () => {
    account = { state: "signed_out" };
    await openSettings();
    act(() => importButton().focus());
    await userEvent.keyboard("{Enter}");
    await vi.waitFor(() => expect(item("Version folder")).toHaveFocus());
    await userEvent.keyboard("{ArrowDown}");

    expect(item("APK files")).toHaveFocus();
    expect(item("APK files")).toHaveAccessibleDescription("Sign in to import.");
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("menu")).toBeInTheDocument();
    expect(calls("versions_import_apks")).toHaveLength(0);
  });

  it.each([
    [{ state: "signed_out" }, { state: "not_required" }, "Sign in to import."],
    [{ state: "signed_in", email: null }, { state: "required", content: "Made-up terms" }, "Accept Google Play's terms to import"],
  ])("keeps APK files off with an import's reason, and Version folder on", async (status, setup, reason) => {
    account = status;
    terms = setup;
    await openSettings();
    await userEvent.click(importButton());

    await vi.waitFor(() => expect(item("APK files")).toHaveAccessibleDescription(reason));
    expect(item("APK files")).toHaveAttribute("aria-disabled", "true");
    expect(item("Version folder")).not.toHaveAttribute("aria-disabled");
    await userEvent.click(item("APK files"));
    expect(calls("versions_import_apks")).toHaveLength(0);

    await userEvent.click(item("Version folder"));
    expect(calls("versions_import")).toHaveLength(1);
  });
});

describe("Google Play's step in Settings", () => {
  // With no version installed the step shows as Settings opens.
  beforeEach(() => {
    installed = [];
  });

  it.each(["{Enter}", " ", "click"])("opens the terms after Not now with %s, and accepts nothing", async (how) => {
    terms = WAITING;
    await openSettings();
    const review = within(section()).getByRole("button", { name: "Review terms" });
    expect(within(section()).getByText(TERMS_LINE)).toBeInTheDocument();
    const reads = calls("google_setup").length;
    if (how === "click") await userEvent.click(review);
    else {
      act(() => review.focus());
      await userEvent.keyboard(how);
    }

    const dialog = await screen.findByRole("dialog");
    expect(calls("google_setup")).toHaveLength(reads);
    expect(calls("google_accept_terms")).toHaveLength(0);
    await userEvent.keyboard("{Escape}");
    await vi.waitFor(() => expect(dialog).not.toBeInTheDocument());
    await vi.waitFor(() => expect(within(section()).getByRole("button", { name: "Review terms" })).toHaveFocus());
    expect(calls("google_accept_terms")).toHaveLength(0);
  });

  it("offers Retry after a failed setup, and the terms it then finds", async () => {
    terms = "network";
    await openSettings();
    terms = WAITING;
    await userEvent.click(within(section()).getByRole("button", { name: "Retry" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Accept" }));

    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(within(section()).queryByRole("button", { name: /Retry|Review terms/ })).toBeNull();
    await vi.waitFor(() => expect(importButton()).toHaveFocus());
  });

  const failedSetup = (reason: string) => `Couldn't set up Google Play. ${reason}`;
  const OFFLINE = failedSetup("Check your internet connection, then try again.");
  const retryButton = () => within(section()).getByRole("button", { name: "Retry" });

  async function pressRetryAndHold() {
    terms = "network";
    await openSettings();
    setupHeld = deferred();
    // Unlike userEvent, this leaves focus where it was, as WebKit's click does.
    fireEvent.click(retryButton());
  }

  it("keeps the line, with Retry busy and focused, until Google Play answers", async () => {
    await pressRetryAndHold();
    const reads = calls("google_setup").length;

    expect(within(section()).getByText(OFFLINE)).toBeInTheDocument();
    expect(retryButton()).toHaveAttribute("aria-busy", "true");
    expect(retryButton()).toHaveAttribute("aria-disabled", "true");
    expect(retryButton()).toHaveFocus();
    await userEvent.click(retryButton());
    await userEvent.keyboard("{Enter}");
    expect(calls("google_setup")).toHaveLength(reads);

    await act(async () => setupHeld!.resolve({ state: "not_required" }));
    expect(within(section()).queryByText(OFFLINE)).toBeNull();
    expect(within(section()).queryByRole("button", { name: "Retry" })).toBeNull();
    expect(importButton()).toHaveFocus();
  });

  it.each([
    ["network", OFFLINE],
    ["refused", failedSetup("Google Play refused the request. Try again later, or sign out and sign in again.")],
  ])("leaves focus on Retry when it fails again with %s", async (kind, line) => {
    await pressRetryAndHold();
    await act(async () => setupHeld!.reject(kind));

    expect(within(section()).getByText(line)).toBeInTheDocument();
    expect(retryButton()).not.toHaveAttribute("aria-busy");
    expect(retryButton()).not.toHaveAttribute("aria-disabled");
    expect(retryButton()).toHaveFocus();
  });

  it("changes to Review terms only once the answer asks for them", async () => {
    await pressRetryAndHold();
    await act(async () => setupHeld!.resolve(WAITING));
    await screen.findByRole("dialog");
    await userEvent.keyboard("{Escape}");

    await vi.waitFor(() => expect(within(section()).getByRole("button", { name: "Review terms" })).toHaveFocus());
    expect(within(section()).queryByRole("button", { name: "Retry" })).toBeNull();
  });

  it("leaves focus where the player moved it while Retry was busy", async () => {
    await pressRetryAndHold();
    const settings = within(nav()).getByRole("button", { name: "Settings" });
    act(() => settings.focus());
    await act(async () => setupHeld!.resolve({ state: "not_required" }));

    expect(settings).toHaveFocus();
  });

  it("gives the sidebar focus back after terms that open by themselves later", async () => {
    terms = WAITING;
    await openSettings();
    await userEvent.click(within(section()).getByRole("button", { name: "Review terms" }));
    await screen.findByRole("dialog");
    await userEvent.keyboard("{Escape}");
    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    await signOut();
    await userEvent.click(within(nav()).getByRole("button", { name: "Sign in" }));
    await screen.findByRole("dialog");
    await userEvent.keyboard("{Escape}");

    await vi.waitFor(() => expect(within(nav()).getByRole("button", { name: "Settings" })).toHaveFocus());
  });

  it("says nothing of an old import once Google Play has let the player in", async () => {
    await openSettings();
    await choose("APK files");
    terms = WAITING;
    await failApks("terms_not_accepted");
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Accept" }));
    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    await signOut();

    expect(within(section()).queryByText("Sign in to import.")).toBeNull();
  });

  it("shows no line while Google Play is still being asked after an import", async () => {
    await openSettings();
    await choose("APK files");
    setupHeld = deferred();
    await failApks("terms_not_accepted");

    expect(importButton()).toHaveAccessibleName("Import");
    expect(within(section()).queryByText("Checking Google Play…")).toBeNull();
  });

  it("keeps a sign-out's line back while the import still runs", async () => {
    await openSettings();
    await choose("APK files");
    await signOut();
    listHeld = deferred();
    await failApks("not_signed_in");

    expect(importButton()).toHaveAccessibleName("Importing");
    expect(within(section()).queryByText("Sign in to import.")).toBeNull();

    await act(async () => listHeld!.resolve());
    expect(within(section()).getByText("Sign in to import.")).toBeInTheDocument();
  });

  it("still asks to sign in when the terms are read while the sign-out runs", async () => {
    await openSettings();
    await choose("APK files");
    signOutHeld = deferred();
    await userEvent.click(screen.getByRole("button", { name: "Account" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sign out" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Sign out" }));
    await failApks("terms_not_accepted");
    await act(async () => signOutHeld!.resolve());

    expect(within(section()).getByText("Sign in to import.")).toBeInTheDocument();
  });

  it("adds no line for a signed-out player", async () => {
    account = { state: "signed_out" };
    await openSettings();

    expect(within(section()).queryByText("Sign in to import.")).toBeNull();
  });
});

describe("importing APK files", () => {
  it("lists the version, and keeps focus on Import", async () => {
    await openSettings();
    await choose("APK files");
    expect(importButton()).toHaveAttribute("aria-busy", "true");
    await userEvent.click(importButton());
    expect(screen.queryByRole("menu")).toBeNull();

    await act(async () => apks.resolve({ name: IMPORTED }));

    expect(within(section()).getAllByRole("listitem").map((row) => row.textContent)).toEqual([
      `${IMPORTED}Delete`,
      `${OLD}Delete`,
    ]);
    expect(importButton()).toHaveAccessibleName("Import");
    expect(importButton()).toHaveFocus();
    await userEvent.click(within(nav()).getByRole("button", { name: "Survival" }));
    await vi.waitFor(() =>
      expect(screen.getByTestId("profile-pane").querySelector("[data-main-action]")).toHaveTextContent("Play"),
    );
  });

  it.each([
    ["missing_apk", "base.apk", "Pick the files again, adding the Game file (base.apk)."],
    ["missing_apk", "split_config.arm64_v8a.apk", "Pick the files again, adding the Game file (split_config.arm64_v8a.apk)."],
    ["missing_apk", "split_install_pack.apk", "Pick the files again, adding the Asset pack file (split_install_pack.apk)."],
    ["missing_apk", "split_extra_pack.apk", "Pick the files again, adding the split_extra_pack APK."],
    ["mixed_apks", null, "Pick one version's APK files, each only once."],
    ["bad_apk", null, "Those APK files can't be used. Get a fresh copy of them."],
    ["other_app", null, "Pick Minecraft's APK files."],
    ["not_genuine", null, "Pick Minecraft's original APK files from Google Play."],
    ["already_installed", null, "That version is already installed. Pick another version's files."],
    ["busy", null, "Busy right now. Try again in a moment."],
    ["no_space", null, "Not enough disk space. Free some up and try again."],
    ["folder_unwritable", null, "Couldn't save the version. Restart your Mac and try again."],
    ["disk", null, "Couldn't read those files. Check that you can open them, then try again."],
    ["changed", null, "A file changed during the import. Try again."],
    ["too_large", null, "Those files are too large. Get a fresh copy of them."],
    ["own_folder", null, "Pick APK files outside bmac's own data."],
    ["not_signed_in", null, "Sign out, then sign in again."],
    ["not_offered", null, "Use the account that owns the game, or pick another version."],
    ["network", null, "Check your internet connection, then try again."],
    ["unusable", null, "Google Play sent an answer that can't be used. Try again in a moment."],
    ["refused", null, "Google Play refused the request. Try again later, or sign out and sign in again."],
    ["store", null, "If a Keychain prompt appears, allow it, then try again."],
    ["internal", null, "Couldn't import those files. Try again."],
    ["something else", null, "Couldn't import those files. Try again."],
  ])("says what to do after %s %s", async (kind, file, line) => {
    await openSettings();
    await choose("APK files");
    await failApks(kind, file);

    expect(within(section()).getByRole("alert").textContent).toBe(line);
    expect(importButton()).not.toHaveAttribute("aria-disabled");
    expect(importButton()).toHaveFocus();
  });

  it("does not read Google's terms again after another failure", async () => {
    await openSettings();
    const reads = calls("google_setup").length;
    await choose("APK files");
    await failApks("network");

    expect(calls("google_setup")).toHaveLength(reads);
  });

  it.each(["terms_not_accepted", "terms_changed"])("reads Google's terms again after %s", async (kind) => {
    await openSettings();
    const reads = calls("google_setup").length;
    await choose("APK files");
    terms = { state: "required", content: "Made-up terms" };
    await failApks(kind);

    expect(calls("google_setup")).toHaveLength(reads + 1);
    expect(calls("google_accept_terms")).toHaveLength(0);
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
  });

  it.each(["terms_not_accepted", "terms_changed"])("says nothing under Import after %s once accepted", async (kind) => {
    await openSettings();
    await choose("APK files");
    terms = WAITING;
    await failApks(kind);
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Accept" }));

    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(within(section()).queryByText(/terms/)).toBeNull();
    expect(within(section()).queryByRole("button", { name: "Review terms" })).toBeNull();
    await vi.waitFor(() => expect(importButton()).toHaveFocus());
  });

  it("offers Review terms under Import after Not now, and focuses it", async () => {
    await openSettings();
    await choose("APK files");
    terms = WAITING;
    await failApks("terms_not_accepted");
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Not now" }));

    expect(within(section()).getByText(TERMS_LINE)).toBeInTheDocument();
    const review = within(section()).getByRole("button", { name: "Review terms" });
    await vi.waitFor(() => expect(review).toHaveFocus());
    expect(calls("google_accept_terms")).toHaveLength(0);
  });

  it("follows a failed read of the terms, and offers Retry", async () => {
    await openSettings();
    await choose("APK files");
    terms = "network";
    await failApks("terms_changed");

    expect(within(section()).getByRole("alert").textContent).toBe(
      "Couldn't set up Google Play. Check your internet connection, then try again.Retry",
    );
    expect(within(section()).queryByText(/Accept Google/)).toBeNull();

    terms = { state: "not_required" };
    act(() => within(section()).getByRole("button", { name: "Retry" }).focus());
    await userEvent.keyboard("{Enter}");

    expect(within(section()).queryByRole("alert")).toBeNull();
    expect(importButton()).toHaveFocus();
  });

  it.each(["terms_not_accepted", "not_signed_in"])(
    "asks to sign in, and no more once signed in, after %s with a sign-out during the import",
    async (kind) => {
      await openSettings();
      await choose("APK files");
      await signOut();
      await failApks(kind);

      expect(within(section()).getByText("Sign in to import.")).toBeInTheDocument();
      expect(within(section()).queryByText(/terms|Sign out/)).toBeNull();

      await userEvent.click(within(nav()).getByRole("button", { name: "Sign in" }));
      await vi.waitFor(() => expect(within(section()).queryByText("Sign in to import.")).toBeNull());
      expect(within(section()).queryByRole("alert")).toBeNull();
    },
  );

  it("asks to finish signing in under Import while the next sign-in runs", async () => {
    await openSettings();
    await choose("APK files");
    await signOut();
    await failApks("terms_not_accepted");
    signInHeld = true;
    await userEvent.click(within(nav()).getByRole("button", { name: "Sign in" }));

    expect(within(section()).getByText("Finish signing in to Google to import.")).toBeInTheDocument();
  });

  it("keeps Download's words on the profile while Settings names an import", async () => {
    terms = WAITING;
    // A profile whose version is not on this Mac offers Download.
    installed = [];
    await openSettings();
    expect(within(section()).getByText(TERMS_LINE)).toBeInTheDocument();
    await userEvent.click(within(nav()).getByRole("button", { name: "Survival" }));
    expect(screen.getByTestId("profile-pane")).toHaveTextContent("Accept Google Play's terms to download");
  });

  it("stops asking to sign out once the player has", async () => {
    await openSettings();
    await choose("APK files");
    await failApks("not_signed_in");
    await signOut();

    expect(within(section()).queryByText("Sign out, then sign in again.")).toBeNull();
    expect(within(section()).getByText("Sign in to import.")).toBeInTheDocument();
  });

  it("drops an APK failure when a folder import starts, and the other way round", async () => {
    await openSettings();
    await choose("APK files");
    await failApks("other_app");
    await userEvent.click(importButton());
    // Opening the menu alone starts nothing, so the line stays.
    expect(screen.getByText("Pick Minecraft's APK files.")).toBeInTheDocument();
    await userEvent.click(item("Version folder"));
    expect(within(section()).queryByRole("alert")).toBeNull();

    await act(async () => folder.reject("not_a_version"));
    expect(within(section()).getByRole("alert")).toHaveTextContent("Choose a Minecraft version folder.");
    apks = deferred();
    await choose("APK files");
    expect(within(section()).queryByRole("alert")).toBeNull();
  });
});
