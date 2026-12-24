import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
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
  { id: "p2", name: "Creative", version: "1.21.72.01" },
];

function backend({
  list = async (): Promise<unknown> => profiles,
  installed = [{ name: "1.21.72.01" }],
  setup = async (): Promise<unknown> => ({ state: "not_required" }),
} = {}) {
  invoke.mockImplementation((command: string) => {
    switch (command) {
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return setup();
      case "profiles_list":
        return list();
      case "versions_installed":
        return Promise.resolve(installed);
      case "versions_remote":
        return Promise.resolve([{ name: "1.21.72.01", code: 3, beta: false, runs_on_this_mac: true }]);
      case "content_worlds":
        return Promise.resolve([]);
      case "game_check":
        return Promise.resolve({ state: "ready" });
      case "game_launch":
        return Promise.resolve(null);
      default:
        return Promise.reject("unknown");
    }
  });
}

const nav = () => screen.getByRole("navigation", { name: "Library" });
const main = () => screen.getByRole("main");
const retryIn = async (container: () => HTMLElement) => within(container()).findByRole("button", { name: "Retry" });
const press = async (button: HTMLElement) => {
  act(() => button.focus());
  await userEvent.keyboard("{Enter}");
};

describe("The sidebar and profile header by keyboard", () => {
  const scrolled = vi.fn();

  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
    scrolled.mockReset();
    Element.prototype.scrollIntoView = scrolled;
  });

  afterEach(() => {
    Element.prototype.scrollIntoView = () => {};
  });

  it("scrolls the profiles alone, so Settings and the account stay in the window", async () => {
    backend();
    render(<Library />);
    const list = await within(nav()).findByTestId("profile-scroll");

    expect(list).toHaveClass("overflow-y-auto", "min-h-0");
    expect(within(list).getAllByRole("button")).toHaveLength(2);
    expect(list).not.toContainElement(within(nav()).getByRole("button", { name: "Settings" }));
  });

  it("keeps a profile scrolled to clear of the list's edges, for its focus ring", async () => {
    backend();
    render(<Library />);

    expect(await within(nav()).findByTestId("profile-scroll")).toHaveClass("scroll-py-5");
  });

  it("fades each edge of the list that has more behind it", async () => {
    backend();
    render(<Library />);
    const list = await within(nav()).findByTestId("profile-scroll");
    const above = within(nav()).getByTestId("more-above");
    const below = within(nav()).getByTestId("more-below");
    expect(above).toHaveClass("opacity-0", "border-t", "border-border");
    expect(below).toHaveClass("opacity-0", "border-b", "border-border");

    Object.defineProperties(list, { clientHeight: { value: 100 }, scrollHeight: { value: 300 } });
    fireEvent.scroll(list);
    expect(above).toHaveClass("opacity-0");
    expect(below).not.toHaveClass("opacity-0");

    list.scrollTop = 100;
    fireEvent.scroll(list);
    expect(above).not.toHaveClass("opacity-0");
    expect(below).not.toHaveClass("opacity-0");

    list.scrollTop = 200;
    fireEvent.scroll(list);
    expect(above).not.toHaveClass("opacity-0");
    expect(below).toHaveClass("opacity-0");
  });

  it("brings the profile it selects into the list's view", async () => {
    backend();
    render(<Library />);
    const creative = await within(nav()).findByRole("button", { name: "Creative" });
    scrolled.mockClear();

    await press(creative);

    expect(scrolled).toHaveBeenCalledWith({ block: "nearest" });
    expect(scrolled.mock.contexts).toContain(creative);
  });

  it("focuses the selected profile once the sidebar's Retry has loaded the list", async () => {
    let fail = true;
    backend({ list: async () => (fail ? Promise.reject("disk") : profiles) });
    render(<Library />);
    const retry = await retryIn(nav);
    fail = false;

    await press(retry);

    await vi.waitFor(() => expect(within(nav()).getByRole("button", { name: "Survival" })).toHaveFocus());
  });

  it("puts focus back on Retry when the list fails again", async () => {
    backend({ list: async () => Promise.reject("disk") });
    render(<Library />);
    const first = await retryIn(nav);

    await press(first);

    await vi.waitFor(async () => {
      const again = await retryIn(nav);
      expect(again).not.toBe(first);
      expect(again).toHaveFocus();
    });
  });

  it("leaves focus where the player put it while the list loads", async () => {
    let answer: (list: unknown) => void = () => {};
    let fail = true;
    backend({
      list: () => (fail ? Promise.reject("disk") : new Promise((resolve) => (answer = resolve))),
    });
    render(<Library />);
    const retry = await retryIn(nav);
    fail = false;

    await press(retry);
    const settings = within(nav()).getByRole("button", { name: "Settings" });
    act(() => settings.focus());
    await act(async () => answer(profiles));

    await within(nav()).findByRole("button", { name: "Survival" });
    expect(settings).toHaveFocus();
  });

  it("moves focus to the main action when the setup's Retry takes its line away", async () => {
    let fail = true;
    backend({
      installed: [],
      setup: () => (fail ? Promise.reject("network") : new Promise(() => {})),
    });
    render(<Library />);
    const retry = await retryIn(main);
    fail = false;

    await press(retry);

    await vi.waitFor(() => expect(within(main()).queryByRole("alert")).toBeNull());
    expect(within(main()).getByRole("button", { name: "Download" })).toHaveFocus();
  });

  it("lets the arrows reach an off Delete, which says why and does nothing", async () => {
    backend({ list: async () => profiles.slice(0, 1) });
    render(<Library />);
    await press(await within(main()).findByRole("button", { name: "Profile options" }));

    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}");
    const remove = screen.getByRole("menuitem", { name: "Delete" });
    expect(remove).toHaveFocus();
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(remove).toHaveAttribute("data-disabled");
    expect(remove).toHaveAccessibleDescription("Keep at least one profile");

    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("menu")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("highlights an enabled Delete darker than the menu, where the danger colour reads", async () => {
    backend();
    render(<Library />);
    await press(await within(main()).findByRole("button", { name: "Profile options" }));

    const remove = await screen.findByRole("menuitem", { name: "Delete" });
    expect(remove).toHaveClass("data-highlighted:bg-bg-raised");
    expect(remove).not.toHaveClass("data-highlighted:bg-surface-strong");
  });

  it("shows Choose a version once, and still describes the greyed action with it", async () => {
    backend({ list: async () => [{ id: "p1", name: "Survival", version: null }] });
    render(<Library />);
    const action = await within(main()).findByRole("button", { name: "Download" });

    expect(action).toHaveAccessibleDescription("Choose a version");
    const shown = within(main())
      .getAllByText("Choose a version")
      .filter((element) => !element.closest(".sr-only"));
    expect(shown).toHaveLength(1);
  });

  // Faint text on a raised surface is under 4.5 to 1.
  it("draws the options menu's reasons in the muted colour", async () => {
    backend({ list: async () => profiles.slice(0, 1) });
    render(<Library />);

    await press(await within(main()).findByRole("button", { name: "Profile options" }));

    const reason = await screen.findByText("Keep at least one profile");
    expect(reason).toHaveClass("text-text-muted");
    expect(reason).not.toHaveClass("text-text-faint");
  });

  it("keeps the running game's Stop and empty log readable", async () => {
    backend();
    render(<Library />);
    const play = await within(main()).findByRole("button", { name: "Play" });
    await vi.waitFor(() => expect(play).not.toHaveAttribute("aria-disabled"));
    await press(play);
    await act(async () => channels.at(-1)!.onmessage({ event: "started" }));
    expect(within(main()).getByRole("button", { name: "Stop" })).toHaveClass("hover:bg-surface");

    await press(await within(main()).findByRole("button", { name: "Details" }));

    expect(await within(main()).findByText("No lines yet")).toHaveClass("text-text-muted");
  });
});
