import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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

const profiles = [{ id: "p1", name: "Survival", version: "1.21.72.01" }];
const world = (n: number) => ({ id: `w${n}`, name: `World ${n}`, lastPlayed: null, hasIcon: false });
const three = [world(1), world(2), world(3)];

/** The lists the backend gives now, and what an import adds. */
let worlds = three;
let answer: (result: unknown) => void = () => {};

function backend() {
  invoke.mockImplementation((command: string) => {
    switch (command) {
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return Promise.resolve(profiles);
      case "versions_installed":
        return Promise.resolve([{ name: "1.21.72.01" }]);
      case "versions_remote":
        return Promise.resolve([{ name: "1.21.72.01", code: 3, beta: false, runs_on_this_mac: true }]);
      case "content_worlds":
        return Promise.resolve(worlds);
      case "content_packs":
        return Promise.resolve([]);
      case "game_check":
        return Promise.resolve({ state: "ready" });
      case "content_import":
        return new Promise((resolve) => (answer = resolve));
      default:
        return Promise.reject("unknown");
    }
  });
}

const main = () => screen.getByRole("main");
const nav = () => screen.getByRole("navigation", { name: "Library" });
const rowMenu = (name: string) => within(main()).findByRole("button", { name: `More actions for ${name}` });
const tab = (name: string) => within(main()).getByRole("tab", { name });
const startImport = () => userEvent.click(within(main()).getByRole("button", { name: "Import" }));
const imported = (kind: string, id: string) =>
  act(async () => answer({ added: [{ kind, id, name: "Imported" }], failures: [] }));

/** Sizes jsdom has no layout to give. */
function size(element: Element, clientHeight: number, scrollHeight: number) {
  Object.defineProperties(element, {
    clientHeight: { configurable: true, value: clientHeight },
    scrollHeight: { configurable: true, value: scrollHeight },
  });
}

/** Where jsdom, with no layout, has an element on screen. */
function place(element: Element, top: number, bottom: number) {
  Object.defineProperty(element, "getBoundingClientRect", {
    configurable: true,
    value: () => ({ top, bottom }),
  });
}

describe("The content tabs by keyboard", () => {
  const scrolled = vi.fn();
  // What would run as the window changes size.
  const resized = new Set<() => void>();
  const resize = () => act(() => resized.forEach((run) => run()));

  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
  });

  beforeEach(() => {
    worlds = three;
    invoke.mockReset();
    backend();
    resized.clear();
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(private run: () => void) {}
        observe() {
          resized.add(this.run);
        }
        unobserve() {}
        disconnect() {
          resized.delete(this.run);
        }
      },
    );
    scrolled.mockReset();
    Element.prototype.scrollIntoView = function (this: Element, options) {
      scrolled(this, options);
    };
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    Element.prototype.scrollIntoView = () => {};
  });

  it("keeps a row scrolled to clear of the pane's edges, for its focus ring", async () => {
    render(<Library />);
    await rowMenu("World 1");

    expect(main()).toHaveClass("scroll-py-5");
  });

  it("marks each edge of the pane that has more behind it", async () => {
    render(<Library />);
    await rowMenu("World 1");
    const pane = main().parentElement!;
    const above = within(pane).getByTestId("more-above");
    const below = within(pane).getByTestId("more-below");
    expect(main()).not.toContainElement(above);
    expect(below).toHaveClass("opacity-0", "border-b", "from-bg");

    size(main(), 100, 300);
    fireEvent.scroll(main());
    expect(above).toHaveClass("opacity-0");
    expect(below).not.toHaveClass("opacity-0");

    main().scrollTop = 200;
    fireEvent.scroll(main());
    expect(above).not.toHaveClass("opacity-0");
    expect(below).toHaveClass("opacity-0");
  });

  it("brings the focused row back into view when the window changes size", async () => {
    render(<Library />);
    const row = await rowMenu("World 3");
    act(() => row.focus());
    scrolled.mockClear();

    size(main(), 100, 300);
    await resize();
    expect(scrolled).toHaveBeenCalledWith(row, { block: "nearest" });
  });

  it("leaves the pane where the player scrolled it while nothing changes size", async () => {
    render(<Library />);
    const row = await rowMenu("World 3");
    size(main(), 100, 300);
    await resize();
    act(() => row.focus());
    scrolled.mockClear();

    main().scrollTop = 40;
    fireEvent.scroll(main());
    await resize();
    expect(scrolled).not.toHaveBeenCalled();
    expect(within(main().parentElement!).getByTestId("more-above")).not.toHaveClass("opacity-0");
  });

  /** A focused row in view in a pane from 0 to 100. */
  async function focusedRow() {
    render(<Library />);
    const row = await rowMenu("World 3");
    place(main(), 0, 100);
    place(row, 20, 60);
    size(main(), 100, 300);
    await resize();
    act(() => row.focus());
    scrolled.mockClear();
    return row;
  }

  it("leaves the pane alone at a change of size once the player has scrolled away from the focused row", async () => {
    const row = await focusedRow();
    place(row, -900, -860);
    fireEvent.scroll(main());

    size(main(), 99, 300);
    await resize();
    size(main(), 99, 344);
    await resize();
    expect(scrolled).not.toHaveBeenCalled();
  });

  it("goes by where the row was before the size changed, whatever scrolls first", async () => {
    const row = await focusedRow();
    place(row, -900, -860);
    fireEvent.scroll(main());

    // The browser's own clamp can bring the row into sight, and its scroll event can beat the resize.
    size(main(), 100, 200);
    place(row, 10, 50);
    fireEvent.scroll(main());
    await resize();
    expect(scrolled).not.toHaveBeenCalled();
  });

  it("keeps a row that was in view there over several steps of a shrinking window", async () => {
    const row = await focusedRow();
    for (const height of [50, 40, 30]) {
      place(row, height - 10, height + 30);
      size(main(), height, 300);
      // Bringing it back puts it inside the pane again.
      scrolled.mockImplementationOnce(() => place(row, 0, 25));
      fireEvent.scroll(main());
      await resize();
    }
    expect(scrolled).toHaveBeenCalledTimes(3);
  });

  it("leaves the sidebar alone at a change of size once the player has scrolled away", async () => {
    render(<Library />);
    const profile = await within(nav()).findByRole("button", { name: "Survival" });
    const box = within(nav()).getByTestId("profile-scroll");
    place(box, 0, 100);
    place(profile, 10, 60);
    act(() => profile.focus());
    place(profile, -500, -450);
    fireEvent.scroll(box);
    scrolled.mockClear();

    size(box, 90, 300);
    await resize();
    expect(scrolled).not.toHaveBeenCalled();
  });

  /**
   * As much of the browser's layout as an animation touches: `box` shows 100 px of content `tall` px high, and an
   * element drawn 40 px below its own place adds to what the box can scroll to, unless something in the box clips it.
   */
  function drawnBelow(box: HTMLElement, moving: () => Element | null, tall: () => number) {
    Object.defineProperties(box, {
      clientHeight: { configurable: true, value: 100 },
      scrollHeight: {
        configurable: true,
        get: () => {
          const clip = moving()?.closest(".overflow-clip");
          const clipped = clip != null && clip !== box && box.contains(clip);
          return tall() + (moving() === null || clipped ? 0 : 40);
        },
      },
    });
  }

  it("draws no cue in the sidebar for a selection sliding in from below", async () => {
    render(<Library />);
    const profile = await within(nav()).findByRole("button", { name: "Survival" });
    await userEvent.click(within(nav()).getByRole("button", { name: "Settings" }));
    const box = within(nav()).getByTestId("profile-scroll");
    const below = within(box.parentElement!).getByTestId("more-below");
    let tall = 100;
    drawnBelow(box, () => profile.querySelector(":scope > .absolute"), () => tall);

    await userEvent.click(profile);
    expect(profile).toHaveAttribute("aria-current", "page");
    expect(below).toHaveClass("opacity-0");

    tall = 140;
    await resize();
    expect(below).not.toHaveClass("opacity-0");
  });

  it("draws no cue in the pane for rows sliding up into a deleted one's place", async () => {
    render(<Library />);
    await within(nav()).findByRole("button", { name: "Survival" });
    await userEvent.click(within(nav()).getByRole("button", { name: "Settings" }));
    const row = (await within(main()).findByText("1.21.72.01")).closest("li");
    const below = within(main().parentElement!).getByTestId("more-below");
    let tall = 100;
    drawnBelow(main(), () => row, () => tall);
    await resize();
    expect(below).toHaveClass("opacity-0");

    tall = 140;
    await resize();
    expect(below).not.toHaveClass("opacity-0");
  });

  it("gives the profiles' text the whole row where scroll bars take space", async () => {
    render(<Library />);
    await within(nav()).findByRole("button", { name: "Survival" });

    expect(within(nav()).getByTestId("profile-scroll")).toHaveClass(
      "[scrollbar-width:none]",
      "[&::-webkit-scrollbar]:hidden",
    );
  });

  it("brings the focused profile back into view when the window changes size", async () => {
    render(<Library />);
    const profile = await within(nav()).findByRole("button", { name: "Survival" });
    act(() => profile.focus());
    scrolled.mockClear();

    size(within(nav()).getByTestId("profile-scroll"), 40, 300);
    await resize();
    expect(scrolled).toHaveBeenCalledWith(profile, { block: "nearest" });
  });

  it("moves focus to the selected tab when an import leaves the focused row's tab", async () => {
    render(<Library />);
    const row = await rowMenu("World 2");
    await startImport();
    act(() => row.focus());

    await imported("resource_pack", "new");
    expect(tab("Resource packs")).toHaveAttribute("aria-selected", "true");
    await waitFor(() => expect(tab("Resource packs")).toHaveFocus());
  });

  it("moves focus to the row in its place when a reload takes the focused row away", async () => {
    render(<Library />);
    const row = await rowMenu("World 2");
    await startImport();
    act(() => row.focus());

    worlds = [world(1), world(3)];
    await imported("world", "w1");
    await waitFor(async () => expect(await rowMenu("World 3")).toHaveFocus());
  });

  it("moves focus to the selected tab when a reload takes the only row away", async () => {
    worlds = [world(1)];
    render(<Library />);
    const row = await rowMenu("World 1");
    await startImport();
    act(() => row.focus());

    worlds = [];
    await imported("world", "gone");
    await waitFor(() => expect(tab("Worlds")).toHaveFocus());
  });

  it("leaves focus alone when a row goes that no longer has it", async () => {
    render(<Library />);
    const row = await rowMenu("World 2");
    await startImport();
    act(() => row.focus());
    await act(async () => row.blur());

    worlds = [world(1), world(3)];
    await imported("world", "w1");
    await waitFor(() => expect(within(main()).queryByRole("button", { name: "More actions for World 2" })).toBeNull());
    expect(document.body).toHaveFocus();
  });

  /** An import under way, with World 2's row focused. */
  async function importingFrom(name: string) {
    render(<Library />);
    const row = await rowMenu(name);
    await startImport();
    act(() => row.focus());
    return row;
  }
  const reloadWithoutWorld2 = async () => {
    worlds = [world(1), world(3)];
    await imported("world", "w1");
    await waitFor(() => expect(within(main()).queryByText("World 2")).toBeNull());
  };

  it("forgets the row once focus has been to the sidebar", async () => {
    await importingFrom("World 2");
    const profile = within(nav()).getByRole("button", { name: "Survival" });
    act(() => profile.focus());
    await act(async () => profile.blur());

    await reloadWithoutWorld2();
    expect(document.body).toHaveFocus();
  });

  it("forgets the row once focus has been to the header", async () => {
    await importingFrom("World 2");
    const options = within(main()).getByRole("button", { name: "Profile options" });
    act(() => options.focus());
    await act(async () => options.blur());

    await reloadWithoutWorld2();
    expect(document.body).toHaveFocus();
  });

  it("still moves focus on when the row goes while its menu is open", async () => {
    const row = await importingFrom("World 2");
    await userEvent.click(row);
    await screen.findByRole("menu");

    await reloadWithoutWorld2();
    await waitFor(async () => expect(await rowMenu("World 3")).toHaveFocus());
  });

  it("keeps the confirmation's Delete readable while hovered and while off", async () => {
    render(<Library />);
    await userEvent.click(await rowMenu("World 1"));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Delete" }));
    const confirm = within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Delete" });

    // A stronger fill of its own colour takes the label under 4.5 to 1, and so does fading the button.
    expect(confirm).toHaveClass("hover:bg-danger/6");
    expect(confirm).toHaveClass("aria-disabled:text-text-muted", "aria-disabled:hover:bg-transparent");
    expect(confirm).not.toHaveClass("aria-disabled:opacity-60");
  });

  it("pads an empty tab too little to make the pane scroll to nothing", async () => {
    worlds = [];
    render(<Library />);
    const empty = (await within(main()).findByText("No worlds yet")).parentElement;

    expect(empty).toHaveClass("py-4");
  });

  it("keeps the sign-in hint its width beside a long profile name", async () => {
    const reply = invoke.getMockImplementation();
    invoke.mockImplementation((command: string, ...rest: unknown[]) =>
      command === "google_status" ? Promise.resolve({ state: "signed_out" }) : reply?.(command, ...rest),
    );
    render(<Library />);

    // Squeezed, it wraps to a word or two a line.
    expect(await within(main()).findByText("Use the Google account that owns the game.")).toHaveClass("shrink-0", "max-[1104px]:order-last");
  });
});
