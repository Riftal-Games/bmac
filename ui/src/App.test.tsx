import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

function backend() {
  invoke.mockImplementation(async (command: string) => {
    if (command === "app_version") return "1.2.3";
    if (command === "google_status") return { state: "signed_out" };
    if (command === "profiles_list") return [{ id: "p1", name: "Default", version: null }];
    return [];
  });
}

describe("App", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("shows the Welcome screen and no sidebar outside developer mode", async () => {
    backend();
    render(<App devMode={false} />);
    expect(await screen.findByRole("heading", { name: "bmac" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation")).toBeNull();
    expect(screen.queryByRole("heading", { name: "Get the game" })).toBeNull();
    expect(screen.queryByRole("contentinfo")).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });

  it("opens the library frame on the first profile in developer mode", async () => {
    backend();
    render(<App devMode />);
    const nav = await screen.findByRole("navigation", { name: "Library" });
    expect(await within(nav).findByRole("button", { name: "Default" })).toHaveAttribute("aria-current", "page");
    expect(within(nav).getByRole("button", { name: "Get the game" })).not.toHaveAttribute("aria-current");
    expect(within(nav).getByRole("button", { name: "Settings" })).not.toHaveAttribute("aria-current");
    const main = screen.getByRole("main");
    expect(within(main).getByRole("heading", { level: 1, name: "Default" })).toBeInTheDocument();
    expect(within(main).getByTestId("profile-version")).toHaveTextContent("Choose a version");
    expect(await within(nav).findByRole("button", { name: "Sign in" })).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("profiles_list");
    expect(invoke).toHaveBeenCalledWith("versions_installed");
    expect(screen.queryByRole("contentinfo")).toBeNull();
  });

  it("shows the version in Settings in developer mode", async () => {
    backend();
    render(<App devMode />);
    const nav = await screen.findByRole("navigation", { name: "Library" });

    await userEvent.click(within(nav).getByRole("button", { name: "Settings" }));

    const main = screen.getByRole("main");
    expect(within(main).getByRole("heading", { name: "Settings" })).toBeInTheDocument();
    expect(await within(main).findByTestId("app-version")).toHaveTextContent("bmac 1.2.3");
    expect(invoke).toHaveBeenCalledWith("app_version");
  });
});
