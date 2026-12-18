import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Library } from "./Library";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

function backend(version: () => Promise<string> = async () => "1.2.3") {
  invoke.mockImplementation(async (command: string) => {
    if (command === "app_version") return version();
    if (command === "google_status") return { state: "signed_out" };
    return [];
  });
}

const nav = () => screen.getByRole("navigation", { name: "Library" });
const place = (name: string) => within(nav()).getByRole("button", { name });

describe("Library", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("starts on Get the game, with Settings pinned below it above the account slot", async () => {
    backend();
    render(<Library />);
    expect(place("Get the game")).toHaveAttribute("aria-current", "page");
    expect(await within(screen.getByRole("main")).findByRole("heading", { name: "Get the game" })).toBeVisible();

    const slot = screen.getByTestId("account-slot");
    expect(nav().lastElementChild).toBe(slot);
    expect(place("Settings").compareDocumentPosition(slot) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(await within(slot).findByRole("button", { name: "Sign in" })).toBeInTheDocument();
    const buttons = within(nav()).getAllByRole("button");
    expect(buttons.map((button) => button.textContent)).toEqual(["Get the game", "Settings", "Sign in"]);
  });

  it("shares one account between the corner and Get the game", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "google_status") return { state: "signed_out" };
      if (command === "google_sign_in") return { state: "signed_in", email: "player@example.com" };
      if (command === "google_setup") return { state: "not_required" };
      if (command === "versions_remote") return [{ name: "1.21.72.01", code: 1, beta: false, runs_on_this_mac: true }];
      throw new Error(`unexpected command ${command}`);
    });
    render(<Library />);
    const download = await screen.findByRole("button", { name: "Download 1.21.72.01" });
    await vi.waitFor(() => expect(download).toHaveAccessibleDescription("Sign in to download."));

    await userEvent.click(within(screen.getByTestId("account-slot")).getByRole("button", { name: "Sign in" }));

    await vi.waitFor(() => expect(download).toBeEnabled());
    expect(invoke.mock.calls.filter(([command]) => command === "google_status")).toHaveLength(1);
    expect(invoke.mock.calls.filter(([command]) => command === "google_setup")).toHaveLength(1);
  });

  it("shows only the Settings heading and the version once Settings is pressed", async () => {
    backend();
    render(<Library />);

    await userEvent.click(place("Settings"));

    expect(place("Settings")).toHaveAttribute("aria-current", "page");
    expect(place("Get the game")).not.toHaveAttribute("aria-current");
    const main = screen.getByRole("main");
    expect(within(main).getAllByRole("heading").map((heading) => heading.textContent)).toEqual(["Settings"]);
    expect(await within(main).findByTestId("app-version")).toHaveTextContent("bmac 1.2.3");
    expect(within(main).queryAllByRole("button")).toEqual([]);
    expect(within(main).queryByRole("heading", { name: "Get the game" })).toBeNull();
  });

  it("goes back to Get the game without losing it", async () => {
    backend();
    render(<Library />);
    await screen.findByRole("button", { name: "Sign in" });
    const calls = invoke.mock.calls.filter(([command]) => command === "versions_remote").length;

    await userEvent.click(place("Settings"));
    await userEvent.click(place("Get the game"));

    expect(place("Get the game")).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("heading", { name: "Get the game" })).toBeVisible();
    expect(screen.queryByRole("heading", { name: "Settings" })).toBeNull();
    expect(invoke.mock.calls.filter(([command]) => command === "versions_remote")).toHaveLength(calls);
  });

  it("reaches the places with Tab and opens one with Enter", async () => {
    backend();
    render(<Library />);
    const user = userEvent.setup();

    await user.tab();
    expect(place("Get the game")).toHaveFocus();
    await user.tab();
    expect(place("Settings")).toHaveFocus();
    expect(place("Settings").className).toContain("focus-visible:outline-accent");

    await user.keyboard("{Enter}");
    expect(place("Settings")).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("heading", { name: "Settings" })).toBeInTheDocument();
  });

  it("shows a loading state while the version is unknown", async () => {
    backend(() => new Promise(() => {}));
    render(<Library />);
    await userEvent.click(place("Settings"));
    const main = screen.getByRole("main");
    expect(within(main).getByRole("status", { name: "Loading version" })).toBeInTheDocument();
    expect(within(main).queryByTestId("app-version")).toBeNull();
  });

  it("offers Retry when the version can't be read, and shows it once the retry works", async () => {
    const version = vi.fn<() => Promise<string>>();
    version.mockRejectedValueOnce(new Error("no backend")).mockResolvedValueOnce("1.2.3");
    backend(version);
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
