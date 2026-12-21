import { render, screen, within } from "@testing-library/react";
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

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Fresh", version: null },
];

const remote = [
  { name: "1.21.90.20", code: 5, beta: true, runs_on_this_mac: true },
  { name: "1.21.80.03", code: 4, beta: false, runs_on_this_mac: true },
  { name: "1.21.72.01", code: 3, beta: false, runs_on_this_mac: true },
];

const signedIn = { state: "signed_in", email: "player@example.com" };

type Create = (name: string, version: string | null) => Promise<unknown>;

// Profiles live in a store the commands share, so the list read after a create holds the new profile.
function backend({
  account = async (): Promise<unknown> => signedIn,
  installed = async (): Promise<unknown> => [{ name: "1.21.72.01" }],
  create,
}: {
  account?: () => Promise<unknown>;
  installed?: () => Promise<unknown>;
  create?: Create;
} = {}) {
  let store = profiles.map((profile) => ({ ...profile }));
  const made =
    create ??
    (async (name: string, version: string | null) => {
      const profile = { id: `p${store.length + 1}`, name, version };
      store = [...store, profile];
      return profile;
    });
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case "google_status":
        return account();
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return Promise.resolve(store);
      case "profiles_create":
        return made(String(args?.name), (args?.version as string | null) ?? null);
      case "versions_installed":
        return installed();
      case "versions_remote":
        return Promise.resolve(remote);
      case "content_worlds":
        return Promise.resolve([]);
      case "versions_download":
        return new Promise(() => {});
      case "game_check":
        return Promise.resolve({ state: "engine_missing" });
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
}

// The open sheet hides the frame from the accessibility tree, which drops the sidebar's name, so it is found by its
// label attribute whether the sheet is open or not.
const nav = () => document.querySelector<HTMLElement>('nav[aria-label="Library"]')!;
const sheet = () => screen.getByRole("dialog", { name: "New profile" });
const nameField = () => within(sheet()).getByRole("textbox", { name: "Name" });
const versionPicker = () => within(sheet()).getByRole("combobox");
const createButton = () => within(sheet()).getByRole("button", { name: /^Create/ });
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);

async function openSheet() {
  await within(nav()).findByRole("button", { name: "Survival" });
  await userEvent.click(within(nav()).getByRole("button", { name: "New profile" }));
  return sheet();
}

describe("The New profile sheet", () => {
  beforeAll(() => {
    // Radix Select captures the pointer and scrolls the highlighted option into view; jsdom has neither.
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  it("opens from under the profile list with focus in an empty Name and the newest installed version", async () => {
    backend({ installed: async () => [{ name: "1.21.80.03" }, { name: "1.21.72.01" }] });
    render(<Library />);
    await openSheet();

    expect(within(sheet()).getByRole("heading", { name: "New profile" })).toBeInTheDocument();
    expect(nameField()).toHaveFocus();
    expect(nameField()).toHaveValue("");
    expect(nameField()).toHaveAttribute("placeholder", "Profile name");
    expect(within(sheet()).getByRole("group", { name: "Version" })).toContainElement(versionPicker());
    expect(versionPicker()).toHaveAccessibleName("Version 1.21.80.03");
    expect(within(sheet()).queryByText("Not downloaded")).toBeNull();
  });

  it("falls back to the newest available version when none is installed, and marks it Not downloaded", async () => {
    backend({ installed: async () => [] });
    render(<Library />);
    await openSheet();

    await vi.waitFor(() => expect(versionPicker()).toHaveAccessibleName("Version 1.21.80.03"));
    expect(within(sheet()).getByText("Not downloaded")).toBeVisible();
  });

  it("closes on Cancel and on Escape without calling the backend, and opens empty again", async () => {
    backend();
    render(<Library />);
    await openSheet();
    await userEvent.type(nameField(), "Draft");

    await userEvent.click(within(sheet()).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(within(nav()).getByRole("button", { name: "New profile" })).toHaveFocus();

    await openSheet();
    expect(nameField()).toHaveValue("");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(calls("profiles_create")).toHaveLength(0);
  });

  it("creates the profile once with the trimmed name and version, and selects it", async () => {
    backend();
    render(<Library />);
    await openSheet();

    expect(createButton()).toHaveTextContent(/^Create$/);
    await userEvent.type(nameField(), "  Hardcore  ");
    await userEvent.click(createButton());

    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(calls("profiles_create")).toEqual([["profiles_create", { name: "Hardcore", version: "1.21.72.01" }]]);
    const item = within(nav()).getByRole("button", { name: "Hardcore" });
    expect(item).toHaveAttribute("aria-current", "page");
    expect(item).toHaveFocus();
    expect(
      await within(screen.getByRole("main")).findByRole("heading", { level: 1, name: "Hardcore" }),
    ).toBeInTheDocument();
    expect(calls("versions_download")).toHaveLength(0);
  });

  it("reads Create and download for a version not on this Mac, and starts it the header's way", async () => {
    backend();
    render(<Library />);
    await openSheet();
    await userEvent.type(nameField(), "Next");

    await userEvent.click(versionPicker());
    await userEvent.click(await screen.findByRole("option", { name: "1.21.80.03" }));
    expect(within(sheet()).getByText("Not downloaded")).toBeVisible();
    expect(createButton()).toHaveAccessibleName("Create and download");

    await userEvent.click(createButton());

    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(calls("profiles_create")).toEqual([["profiles_create", { name: "Next", version: "1.21.80.03" }]]);
    expect(calls("versions_download")).toEqual([
      ["versions_download", { name: "1.21.80.03", onEvent: channels[0] }],
    ]);
    const main = screen.getByTestId("profile-pane");
    expect(within(main).getByRole("heading", { level: 1, name: "Next" })).toBeInTheDocument();
    expect(within(main).getByTestId("download-card")).toBeInTheDocument();
  });

  it("reads Create when a download can't start, as while signed out, and downloads nothing", async () => {
    backend({ account: async () => ({ state: "signed_out" }) });
    render(<Library />);
    await openSheet();
    await userEvent.type(nameField(), "Later");
    await userEvent.click(versionPicker());
    await userEvent.click(await screen.findByRole("option", { name: "1.21.80.03" }));

    expect(within(sheet()).getByText("Not downloaded")).toBeVisible();
    expect(createButton()).toHaveAccessibleName("Create");
    await userEvent.click(createButton());

    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(calls("profiles_create")).toEqual([["profiles_create", { name: "Later", version: "1.21.80.03" }]]);
    expect(calls("versions_download")).toHaveLength(0);
  });

  it("keeps Create off for an empty name, saying why, and calls nothing", async () => {
    backend();
    render(<Library />);
    await openSheet();

    expect(createButton()).toHaveAttribute("aria-disabled", "true");
    await userEvent.type(nameField(), "   ");
    expect(within(sheet()).getByText("Enter a name")).toBeVisible();
    expect(createButton()).toHaveAttribute("aria-disabled", "true");
    expect(createButton()).toHaveAccessibleDescription("Enter a name");

    await userEvent.click(createButton());
    await userEvent.keyboard("{Enter}");
    expect(calls("profiles_create")).toHaveLength(0);
    expect(sheet()).toBeInTheDocument();
  });

  it("keeps Create off for a name over 40 characters, and allows 40", async () => {
    backend();
    render(<Library />);
    await openSheet();

    await userEvent.type(nameField(), "é".repeat(41));
    expect(within(sheet()).getByText("Use 40 characters or fewer")).toBeVisible();
    expect(nameField()).toHaveAttribute("aria-invalid", "true");
    expect(createButton()).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(createButton());
    expect(calls("profiles_create")).toHaveLength(0);

    await userEvent.type(nameField(), "{Backspace}");
    await vi.waitFor(() => expect(within(sheet()).queryByText("Use 40 characters or fewer")).toBeNull());
    expect(createButton()).not.toHaveAttribute("aria-disabled");
  });

  it("stays open with one line when creating fails, and can try again", async () => {
    let fail = true;
    backend({
      create: async (name, version) => {
        if (fail) throw "disk";
        return { id: "p9", name, version };
      },
    });
    render(<Library />);
    await openSheet();
    await userEvent.type(nameField(), "Hardcore");

    await userEvent.click(createButton());

    expect(await within(sheet()).findByRole("alert")).toHaveTextContent(
      "Couldn't create the profile. Check your Mac's free space, then try again.",
    );
    expect(within(sheet()).getAllByRole("alert")).toHaveLength(1);
    expect(within(nav()).queryByRole("button", { name: "Hardcore", hidden: true })).toBeNull();
    expect(createButton()).not.toHaveAttribute("aria-busy");

    fail = false;
    await userEvent.click(createButton());
    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(calls("profiles_create")).toHaveLength(2);
  });

  it("stays open and busy while the profile is being created", async () => {
    backend({ create: () => new Promise(() => {}) });
    render(<Library />);
    await openSheet();
    await userEvent.type(nameField(), "Slow");

    await userEvent.click(createButton());
    expect(createButton()).toHaveAttribute("aria-busy", "true");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(createButton());

    expect(sheet()).toBeInTheDocument();
    expect(calls("profiles_create")).toHaveLength(1);
  });
});
