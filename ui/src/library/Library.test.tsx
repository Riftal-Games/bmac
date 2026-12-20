import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Library } from "./Library";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative builds", version: "1.21.80.03" },
  { id: "p3", name: "Fresh", version: null },
];

type Backend = {
  version?: () => Promise<string>;
  profiles?: () => Promise<unknown>;
  installed?: () => Promise<unknown>;
  remote?: () => Promise<unknown>;
  setVersion?: (id: string, version: string) => Promise<unknown>;
};

const remoteList = [
  { name: "1.21.90.20", code: 5, beta: true, runs_on_this_mac: true },
  { name: "1.21.80.03", code: 4, beta: false, runs_on_this_mac: true },
  { name: "1.21.72.01", code: 3, beta: false, runs_on_this_mac: true },
  { name: "1.21.60.10", code: 2, beta: false, runs_on_this_mac: true },
  { name: "1.16.0.2", code: 1, beta: false, runs_on_this_mac: false },
];

// Profiles live in a store the commands share, so a list fetched after a change sees it, as with the real backend.
function backend({
  version = async () => "1.2.3",
  profiles: list,
  installed = async () => [{ name: "1.21.72.01" }],
  remote = async () => remoteList,
  setVersion,
}: Backend = {}) {
  let store = profiles.map((profile) => ({ ...profile }));
  const save =
    setVersion ??
    (async (id: string, chosen: string) => {
      store = store.map((profile) => (profile.id === id ? { ...profile, version: chosen } : profile));
      return store.find((profile) => profile.id === id);
    });
  invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
    if (command === "app_version") return version();
    if (command === "google_status") return { state: "signed_out" };
    if (command === "profiles_list") return list ? list() : store;
    if (command === "profiles_set_version") return save(String(args?.id), String(args?.version));
    if (command === "versions_installed") return installed();
    if (command === "versions_remote") return remote();
    return [];
  });
}

const nav = () => screen.getByRole("navigation", { name: "Library" });
const group = () => within(nav()).getByRole("group", { name: "Profiles" });
const place = (name: string) => within(nav()).getByRole("button", { name });
const picker = () => within(screen.getByRole("main")).getByRole("combobox");
const findPicker = () => within(screen.getByRole("main")).findByRole("combobox");
const options = (name: string) =>
  within(screen.getByRole("group", { name }))
    .getAllByRole("option")
    .map((option) => option.textContent);
const calls = (name: string) => invoke.mock.calls.filter(([command]) => command === name).length;

describe("Library", () => {
  beforeAll(() => {
    // Radix Select captures the pointer and scrolls the highlighted option into view; jsdom has neither.
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
  });

  it("lists the profiles in order, each with its version line, and selects the first", async () => {
    backend();
    render(<Library />);
    await within(nav()).findByRole("button", { name: "Survival" });

    const items = within(group()).getAllByRole("button");
    expect(items).toHaveLength(3);
    expect(items[0]).toHaveAccessibleName("Survival");
    expect(items[0]).toHaveAccessibleDescription("1.21.72.01");
    expect(items[1]).toHaveAccessibleName("Creative builds");
    expect(items[1]).toHaveAccessibleDescription("1.21.80.03 · Not downloaded");
    expect(items[2]).toHaveAccessibleName("Fresh");
    expect(items[2]).toHaveAccessibleDescription("No version");
    expect(items[0]).toHaveAttribute("aria-current", "page");
    expect(items[1]).not.toHaveAttribute("aria-current");
    expect(place("Get the game")).not.toHaveAttribute("aria-current");
  });

  it("keeps Get the game below the profiles, and Settings pinned above the account slot", async () => {
    backend();
    render(<Library />);
    await within(nav()).findByRole("button", { name: "Survival" });

    const slot = screen.getByTestId("account-slot");
    expect(nav().lastElementChild).toBe(slot);
    expect(await within(slot).findByRole("button", { name: "Sign in" })).toBeInTheDocument();
    const buttons = within(nav()).getAllByRole("button");
    const order = ["Survival", "Creative builds", "Fresh", "Get the game", "Settings", "Sign in"];
    order.forEach((name, index) => expect(buttons[index]).toHaveAccessibleName(name));
    expect(buttons).toHaveLength(order.length);
  });

  it("shows the selected profile's name and version in the main pane, with no Not downloaded badge", async () => {
    backend();
    render(<Library />);
    const main = screen.getByRole("main");

    expect(await within(main).findByRole("heading", { level: 1, name: "Survival" })).toBeVisible();
    expect(picker()).toHaveAccessibleName("Version 1.21.72.01");
    expect(within(main).queryByText("Not downloaded")).toBeNull();
    expect(within(main).getAllByRole("button").map((button) => button.textContent)).toEqual(["Sign in to play"]);

    await userEvent.click(place("Creative builds"));

    expect(place("Creative builds")).toHaveAttribute("aria-current", "page");
    expect(place("Survival")).not.toHaveAttribute("aria-current");
    expect(within(main).getAllByRole("heading").map((heading) => heading.textContent)).toEqual(["Creative builds"]);
    expect(picker()).toHaveAccessibleName("Version 1.21.80.03");
    // The main action reads Download, so only the sidebar says the version isn't on this Mac.
    expect(within(main).queryByText("Not downloaded")).toBeNull();
    expect(place("Creative builds")).toHaveAccessibleDescription("1.21.80.03 · Not downloaded");

    await userEvent.click(place("Fresh"));

    expect(within(main).getByRole("heading", { level: 1, name: "Fresh" })).toBeVisible();
    expect(picker()).toHaveAccessibleName("Choose a version");
    expect(within(main).queryByText("Not downloaded")).toBeNull();
  });

  it("offers installed versions, then releases that run on this Mac and aren't installed", async () => {
    backend({ installed: async () => [{ name: "1.21.72.01" }, { name: "1.20.81.01" }] });
    render(<Library />);
    await userEvent.click(await findPicker());

    expect(options("Installed")).toEqual(["1.21.72.01", "1.20.81.01"]);
    expect(options("Available")).toEqual(["1.21.80.03", "1.21.60.10"]);
    expect(screen.queryByRole("option", { name: "1.21.90.20" })).toBeNull();
    expect(screen.queryByRole("option", { name: "1.16.0.2" })).toBeNull();
    expect(invoke).toHaveBeenCalledWith("versions_remote", { all: false });
    expect(invoke.mock.calls.some(([command, args]) => command === "versions_remote" && args?.all !== false)).toBe(
      false,
    );
  });

  it("sets the chosen version once, and shows it in the header and the sidebar", async () => {
    backend();
    render(<Library />);
    await userEvent.click(await findPicker());
    await userEvent.click(screen.getByRole("option", { name: "1.21.80.03" }));

    await vi.waitFor(() => expect(picker()).toHaveAccessibleName("Version 1.21.80.03"));
    expect(place("Survival")).toHaveAccessibleDescription("1.21.80.03 · Not downloaded");
    await vi.waitFor(() => expect(calls("profiles_list")).toBe(2));
    expect(picker()).toHaveAccessibleName("Version 1.21.80.03");
    expect(place("Survival")).toHaveAccessibleDescription("1.21.80.03 · Not downloaded");
    expect(invoke.mock.calls.filter(([command]) => command === "profiles_set_version")).toEqual([
      ["profiles_set_version", { id: "p1", version: "1.21.80.03" }],
    ]);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps the old version and says what to do when setting it fails", async () => {
    backend({ setVersion: async () => Promise.reject("disk") });
    render(<Library />);
    await userEvent.click(await findPicker());
    await userEvent.click(screen.getByRole("option", { name: "1.21.80.03" }));

    const alert = await within(screen.getByRole("main")).findByRole("alert");
    expect(alert).toHaveTextContent(/^Couldn't save the version\. Check your Mac's free space, then try again\.$/);
    expect(picker()).toHaveAccessibleName("Version 1.21.72.01");
    expect(place("Survival")).toHaveAccessibleDescription("1.21.72.01");
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    expect(calls("profiles_set_version")).toBe(1);

    await userEvent.click(place("Creative builds"));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("still offers installed versions when the list can't load, with one line and Retry", async () => {
    let online = false;
    backend({
      remote: async () => (online ? remoteList : Promise.reject("offline")),
      installed: async () => [{ name: "1.21.72.01" }, { name: "1.20.81.01" }],
    });
    render(<Library />);
    const main = screen.getByRole("main");

    const alert = await within(main).findByRole("alert");
    expect(alert).toHaveTextContent(/^Couldn't load versionsRetry$/);

    await userEvent.click(picker());
    expect(options("Installed")).toEqual(["1.21.72.01", "1.20.81.01"]);
    expect(screen.queryByText("Available")).toBeNull();
    await userEvent.click(screen.getByRole("option", { name: "1.20.81.01" }));
    await vi.waitFor(() => expect(picker()).toHaveAccessibleName("Version 1.20.81.01"));
    expect(calls("profiles_set_version")).toBe(1);

    online = true;
    const before = calls("versions_remote");
    await userEvent.click(within(alert).getByRole("button", { name: "Retry" }));

    await vi.waitFor(() => expect(within(main).queryByRole("alert")).toBeNull());
    expect(picker()).toHaveFocus();
    await userEvent.click(picker());
    expect(options("Available")).toEqual(["1.21.80.03", "1.21.60.10"]);
    expect(calls("versions_remote")).toBe(before + 1);
  });

  it("opens Get the game and Settings from the sidebar, and comes back to the same profile", async () => {
    backend();
    render(<Library />);
    await userEvent.click(await within(nav()).findByRole("button", { name: "Creative builds" }));

    await userEvent.click(place("Get the game"));
    expect(place("Get the game")).toHaveAttribute("aria-current", "page");
    expect(place("Creative builds")).not.toHaveAttribute("aria-current");
    expect(screen.getByRole("heading", { name: "Get the game" })).toBeVisible();
    expect(screen.queryByRole("heading", { name: "Creative builds" })).toBeNull();

    await userEvent.click(place("Settings"));
    const main = screen.getByRole("main");
    expect(within(main).getAllByRole("heading").map((heading) => heading.textContent)).toEqual(["Settings"]);
    expect(await within(main).findByTestId("app-version")).toHaveTextContent("bmac 1.2.3");

    await userEvent.click(place("Creative builds"));
    expect(place("Creative builds")).toHaveAttribute("aria-current", "page");
    expect(within(main).getAllByRole("heading").map((heading) => heading.textContent)).toEqual(["Creative builds"]);
    expect(calls("profiles_list")).toBe(1);
  });

  it("shares one account between the corner and Get the game", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "google_status") return { state: "signed_out" };
      if (command === "google_sign_in") return { state: "signed_in", email: "player@example.com" };
      if (command === "google_setup") return { state: "not_required" };
      if (command === "profiles_list") return profiles;
      if (command === "versions_installed") return [];
      if (command === "versions_remote") return [{ name: "1.21.72.01", code: 1, beta: false, runs_on_this_mac: true }];
      throw new Error(`unexpected command ${command}`);
    });
    render(<Library />);
    await userEvent.click(place("Get the game"));
    const download = await screen.findByRole("button", { name: "Download 1.21.72.01" });
    await vi.waitFor(() => expect(download).toHaveAccessibleDescription("Sign in to download."));

    await userEvent.click(within(screen.getByTestId("account-slot")).getByRole("button", { name: "Sign in" }));

    await vi.waitFor(() => expect(download).toBeEnabled());
    expect(calls("google_status")).toBe(1);
    expect(calls("google_setup")).toBe(1);
  });

  it("goes back to Get the game without fetching its list again", async () => {
    backend();
    render(<Library />);
    await userEvent.click(place("Get the game"));
    await screen.findByRole("button", { name: "Sign in" });
    const remote = calls("versions_remote");

    await userEvent.click(place("Settings"));
    await userEvent.click(place("Get the game"));

    expect(screen.getByRole("heading", { name: "Get the game" })).toBeVisible();
    expect(screen.queryByRole("heading", { name: "Settings" })).toBeNull();
    expect(calls("versions_remote")).toBe(remote);
  });

  it("reaches the profiles and places with Tab and opens one with Enter", async () => {
    backend();
    render(<Library />);
    await within(nav()).findByRole("button", { name: "Survival" });
    const user = userEvent.setup();

    await user.tab();
    expect(place("Survival")).toHaveFocus();
    await user.tab();
    await user.tab();
    expect(place("Fresh")).toHaveFocus();
    expect(place("Fresh").className).toContain("focus-visible:outline-accent");
    await user.keyboard("{Enter}");
    expect(place("Fresh")).toHaveAttribute("aria-current", "page");

    await user.tab();
    expect(place("Get the game")).toHaveFocus();
    await user.tab();
    expect(place("Settings")).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(place("Settings")).toHaveAttribute("aria-current", "page");
  });

  it("puts focus back on the selected profile when Google's terms close over it", async () => {
    let answer: (value: unknown) => void = () => {};
    invoke.mockImplementation(async (command: string) => {
      if (command === "google_status") return { state: "signed_in", email: "player@example.com" };
      if (command === "google_setup") return new Promise((resolve) => (answer = resolve));
      if (command === "profiles_list") return profiles;
      if (command === "versions_installed") return [];
      return [];
    });
    render(<Library />);
    await userEvent.click(await within(nav()).findByRole("button", { name: "Fresh" }));
    await act(async () => answer({ state: "required", content: "<p>Terms</p>" }));

    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Not now" }));

    await vi.waitFor(() => expect(place("Fresh")).toHaveFocus());
    expect(calls("google_accept_terms")).toBe(0);
  });

  it("shows named placeholders while the profiles load, and no profile", async () => {
    backend({ profiles: () => new Promise(() => {}) });
    render(<Library />);

    expect(within(nav()).getByRole("status", { name: "Loading profiles" })).toBeInTheDocument();
    expect(within(screen.getByRole("main")).getByRole("status", { name: "Loading profile" })).toBeInTheDocument();
    expect(within(group()).queryAllByRole("button")).toEqual([]);
    expect(screen.queryByRole("heading", { level: 1 })).toBeNull();
  });

  it("waits for the installed versions before listing, so Not downloaded never flickers in", async () => {
    let answer: (value: unknown) => void = () => {};
    backend({ installed: () => new Promise((resolve) => (answer = resolve)) });
    render(<Library />);
    await vi.waitFor(() => expect(calls("profiles_list")).toBe(1));

    expect(within(nav()).getByRole("status", { name: "Loading profiles" })).toBeInTheDocument();
    expect(within(nav()).queryByRole("button", { name: "Survival" })).toBeNull();

    answer([{ name: "1.21.72.01" }, { name: "1.21.80.03" }]);

    expect(await within(nav()).findByRole("button", { name: "Creative builds" })).toHaveAccessibleDescription(
      "1.21.80.03",
    );
    expect(within(nav()).queryByRole("status", { name: "Loading profiles" })).toBeNull();
  });

  it("shows one line with Retry when the profiles can't load, and the list once the retry works", async () => {
    const list = vi.fn<() => Promise<unknown>>();
    list.mockRejectedValueOnce("disk").mockResolvedValueOnce(profiles);
    backend({ profiles: list });
    render(<Library />);

    const alert = await within(nav()).findByRole("alert");
    expect(alert).toHaveTextContent(/^Couldn't load profilesRetry$/);
    expect(screen.getAllByText("Couldn't load profiles")).toHaveLength(1);
    expect(within(screen.getByRole("main")).queryAllByRole("heading")).toEqual([]);
    expect(within(screen.getByRole("main")).queryByRole("alert")).toBeNull();

    await userEvent.click(within(alert).getByRole("button", { name: "Retry" }));

    expect(await within(nav()).findByRole("button", { name: "Survival" })).toHaveAttribute("aria-current", "page");
    expect(within(nav()).queryByRole("alert")).toBeNull();
    expect(screen.getByRole("heading", { level: 1, name: "Survival" })).toBeVisible();
    expect(list).toHaveBeenCalledTimes(2);
  });

  it("names only the version when the installed list can't be read", async () => {
    backend({ installed: async () => Promise.reject("forbidden") });
    render(<Library />);

    expect(await within(nav()).findByRole("button", { name: "Creative builds" })).toHaveAccessibleDescription(
      "1.21.80.03",
    );
    expect(screen.queryByText(/Not downloaded/)).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("renders a profile name as text, never as markup", async () => {
    const name = '<img src="x" onerror="window.__pwned = true">';
    backend({ profiles: async () => [{ id: "p1", name, version: null }] });
    render(<Library />);

    expect(await within(nav()).findByRole("button", { name })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(name);
    expect(document.querySelector("img")).toBeNull();
    expect((window as { __pwned?: boolean }).__pwned).toBeUndefined();
  });

  it("shows a loading state while the version is unknown", async () => {
    backend({ version: () => new Promise(() => {}) });
    render(<Library />);
    await userEvent.click(place("Settings"));
    const main = screen.getByRole("main");
    expect(within(main).getByRole("status", { name: "Loading version" })).toBeInTheDocument();
    expect(within(main).queryByTestId("app-version")).toBeNull();
  });

  it("offers Retry when the version can't be read, and shows it once the retry works", async () => {
    const version = vi.fn<() => Promise<string>>();
    version.mockRejectedValueOnce(new Error("no backend")).mockResolvedValueOnce("1.2.3");
    backend({ version });
    render(<Library />);
    await userEvent.click(place("Settings"));
    const main = screen.getByRole("main");
    expect(await within(main).findByRole("alert")).toHaveTextContent("Version unavailable");
    expect(within(main).queryByTestId("app-version")).toBeNull();

    await userEvent.click(within(main).getByRole("button", { name: "Retry" }));

    expect(await within(main).findByTestId("app-version")).toHaveTextContent("bmac 1.2.3");
    expect(within(main).queryByRole("alert")).toBeNull();
    expect(version).toHaveBeenCalledTimes(2);
  });
});
