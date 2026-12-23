import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Library } from "./Library";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
  Channel: class {
    onmessage: (message: unknown) => void = () => {};
  },
}));

type Size = { width: number; height: number };
type Profile = { id: string; name: string; version: string | null; window: Size | null };

// `save` stands in for the backend's own answer when a test needs it to fail or wait.
function backend({
  saved = null,
  save,
}: {
  saved?: Size | null;
  save?: (drop: (id: string) => void) => Promise<unknown>;
} = {}) {
  let store: Profile[] = [
    { id: "p1", name: "Survival", version: "1.21.72.01", window: saved },
    { id: "p2", name: "Fresh", version: null, window: null },
  ];
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return Promise.resolve(store);
      case "profiles_set_window": {
        if (save) {
          return save((gone) => {
            store = store.filter((profile) => profile.id !== gone);
          });
        }
        const id = String(args?.id);
        const window = args?.window as Size | null;
        store = store.map((profile) => (profile.id === id ? { ...profile, window } : profile));
        return Promise.resolve(store.find((profile) => profile.id === id));
      }
      case "versions_installed":
        return Promise.resolve([{ name: "1.21.72.01" }]);
      case "versions_remote":
      case "content_worlds":
        return Promise.resolve([]);
      case "game_check":
        return Promise.resolve({ state: "ready" });
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
}

// The area left after the menu bar and Dock is `availWidth` by `availHeight`; by default only a menu bar is taken.
function onScreen(width: number, height: number, availHeight = height - 25, availWidth = width) {
  vi.spyOn(window.screen, "width", "get").mockReturnValue(width);
  vi.spyOn(window.screen, "height", "get").mockReturnValue(height);
  vi.spyOn(window.screen, "availWidth", "get").mockReturnValue(availWidth);
  vi.spyOn(window.screen, "availHeight", "get").mockReturnValue(availHeight);
}

const nav = () => document.querySelector<HTMLElement>('nav[aria-label="Library"]')!;
const optionsButton = () => document.querySelector<HTMLButtonElement>('button[aria-label="Profile options"]')!;
const saves = () => invoke.mock.calls.filter(([called]) => called === "profiles_set_window").map(([, args]) => args);

async function openSheet() {
  await within(nav()).findByRole("button", { name: "Survival" });
  await userEvent.click(screen.getByRole("button", { name: "Profile options" }));
  const menu = await screen.findByRole("menu");
  await userEvent.click(within(menu).getByRole("menuitem", { name: "Window size" }));
  return screen.findByRole("dialog", { name: "Window size" });
}

const offered = (sheet: HTMLElement) =>
  within(sheet)
    .getAllByRole("radio")
    .map((radio) => document.getElementById(radio.getAttribute("aria-labelledby")!)!.textContent);
const radio = (sheet: HTMLElement, name: string) => within(sheet).getByRole("radio", { name });
const save = (sheet: HTMLElement) => within(sheet).getByRole("button", { name: "Save" });
const closed = () => vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

describe("The Window size sheet", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    onScreen(3008, 1692);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("lists the four sizes with the default selected and focused when none is saved", async () => {
    backend();
    render(<Library />);
    const sheet = await openSheet();

    expect(offered(sheet)).toEqual(["1280 × 720", "1600 × 900", "1920 × 1080", "2560 × 1440"]);
    expect(radio(sheet, "1280 × 720")).toBeChecked();
    expect(radio(sheet, "1280 × 720")).toHaveAccessibleDescription("Default");
    expect(radio(sheet, "1280 × 720")).toHaveFocus();
  });

  it("offers only what fits the screen, plus the default", async () => {
    onScreen(1512, 982);
    backend();
    render(<Library />);

    expect(offered(await openSheet())).toEqual(["1280 × 720"]);
  });

  it.each([
    [1920, 1080, ["1280 × 720", "1600 × 900"]],
    [2560, 1440, ["1280 × 720", "1600 × 900", "1920 × 1080"]],
  ])("leaves out the size of a %i × %i display itself", async (width, height, sizes) => {
    onScreen(width, height);
    backend();
    render(<Library />);

    expect(offered(await openSheet())).toEqual(sizes);
  });

  it.each([
    [931, ["1280 × 720"]],
    [932, ["1280 × 720", "1600 × 900"]],
  ])("needs the height and a title bar to fit in %i points", async (availHeight, sizes) => {
    onScreen(1800, 1169, availHeight);
    backend();
    render(<Library />);

    expect(offered(await openSheet())).toEqual(sizes);
  });

  it("leaves out a size wider than the room a side Dock leaves", async () => {
    onScreen(1920, 1200, 1175, 1599);
    backend();
    render(<Library />);

    expect(offered(await openSheet())).toEqual(["1280 × 720"]);
  });

  it("keeps a saved size that does not fit the screen, selected", async () => {
    onScreen(1728, 1117);
    backend({ saved: { width: 2560, height: 1440 } });
    render(<Library />);
    const sheet = await openSheet();

    expect(offered(sheet)).toEqual(["1280 × 720", "1600 × 900", "2560 × 1440"]);
    expect(radio(sheet, "2560 × 1440")).toBeChecked();
  });

  it("shows an unlisted size saved from the CLI as one more choice", async () => {
    backend({ saved: { width: 1440, height: 810 } });
    render(<Library />);
    const sheet = await openSheet();

    expect(offered(sheet)).toEqual(["1280 × 720", "1440 × 810", "1600 × 900", "1920 × 1080", "2560 × 1440"]);
    expect(radio(sheet, "1440 × 810")).toBeChecked();
  });

  it("saves the picked size, gives focus back to the options button and shows it selected next time", async () => {
    backend();
    render(<Library />);
    let sheet = await openSheet();

    await userEvent.click(radio(sheet, "1920 × 1080"));
    await userEvent.click(save(sheet));

    await closed();
    expect(saves()).toEqual([{ id: "p1", window: { width: 1920, height: 1080 } }]);
    expect(optionsButton()).toHaveFocus();
    sheet = await openSheet();
    expect(radio(sheet, "1920 × 1080")).toBeChecked();
  });

  it("saves null for the default", async () => {
    backend({ saved: { width: 1600, height: 900 } });
    render(<Library />);
    const sheet = await openSheet();

    await userEvent.click(radio(sheet, "1280 × 720"));
    await userEvent.click(save(sheet));

    await closed();
    expect(saves()).toStrictEqual([{ id: "p1", window: null }]);
  });

  it("can be picked and saved with the keyboard alone", async () => {
    backend();
    render(<Library />);
    await openSheet();

    await userEvent.keyboard("{ArrowDown>}");
    await userEvent.keyboard("{/ArrowDown}{Enter}");

    await closed();
    expect(saves()).toEqual([{ id: "p1", window: { width: 1600, height: 900 } }]);
  });

  it.each(["Escape", "Cancel"])("changes nothing on %s", async (way) => {
    backend();
    render(<Library />);
    const sheet = await openSheet();
    await userEvent.click(radio(sheet, "1600 × 900"));

    if (way === "Escape") await userEvent.keyboard("{Escape}");
    else await userEvent.click(within(sheet).getByRole("button", { name: "Cancel" }));

    await closed();
    expect(saves()).toEqual([]);
    expect(optionsButton()).toHaveFocus();
  });

  it("stays open with one line when saving fails", async () => {
    backend({ save: () => Promise.reject("disk") });
    render(<Library />);
    const sheet = await openSheet();
    await userEvent.click(radio(sheet, "1600 × 900"));
    await userEvent.click(save(sheet));

    expect(await within(sheet).findByRole("alert")).toHaveTextContent(
      "Couldn't save the size. Check your Mac's free space, then try again.",
    );
    expect(within(sheet).getAllByRole("alert")).toHaveLength(1);
    expect(radio(sheet, "1600 × 900")).toBeChecked();
  });

  it("stays open and saves once while the save runs", async () => {
    backend({ save: () => new Promise(() => {}) });
    render(<Library />);
    const sheet = await openSheet();
    await userEvent.click(radio(sheet, "1600 × 900"));

    await userEvent.click(save(sheet));
    expect(save(sheet)).toHaveAttribute("aria-busy", "true");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(save(sheet));

    expect(sheet).toBeInTheDocument();
    expect(saves()).toHaveLength(1);
  });

  it("closes and drops a profile that no longer exists", async () => {
    backend({
      save: (drop) => {
        drop("p1");
        return Promise.reject("unknown_profile");
      },
    });
    render(<Library />);
    const sheet = await openSheet();
    await userEvent.click(radio(sheet, "1600 × 900"));
    await userEvent.click(save(sheet));

    await closed();
    expect(within(nav()).queryByRole("button", { name: "Survival" })).toBeNull();
    expect(within(nav()).getByRole("button", { name: "Fresh" })).toHaveFocus();
  });
});
