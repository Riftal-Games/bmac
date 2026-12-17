import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

describe("App", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("shows the version reported by the backend in the window footer", async () => {
    invoke.mockResolvedValue("1.2.3");
    render(<App devMode={false} />);
    const footer = screen.getByRole("contentinfo");
    expect(await within(footer).findByTestId("app-version")).toHaveTextContent("v1.2.3");
    expect(within(screen.getByRole("main")).queryByTestId("app-version")).toBeNull();
    expect(invoke).toHaveBeenCalledWith("app_version");
  });

  it("shows a loading state in the footer while the backend has not answered", () => {
    invoke.mockReturnValue(new Promise(() => {}));
    render(<App devMode={false} />);
    const footer = screen.getByRole("contentinfo");
    expect(within(footer).getByRole("status", { name: "Loading version" })).toBeInTheDocument();
    expect(within(footer).queryByTestId("app-version")).toBeNull();
  });

  it("shows an error in the footer when the backend call fails", async () => {
    invoke.mockRejectedValue(new Error("no backend"));
    render(<App devMode={false} />);
    const footer = screen.getByRole("contentinfo");
    expect(await within(footer).findByRole("alert")).toHaveTextContent("Backend unavailable");
    expect(within(footer).queryByTestId("app-version")).toBeNull();
  });

  it("retries the backend call from the error state", async () => {
    invoke.mockRejectedValueOnce(new Error("no backend")).mockResolvedValueOnce("1.2.3");
    render(<App devMode={false} />);
    const footer = screen.getByRole("contentinfo");
    await within(footer).findByRole("alert");

    await userEvent.click(within(footer).getByRole("button", { name: "Retry" }));

    expect(await within(footer).findByTestId("app-version")).toHaveTextContent("v1.2.3");
    expect(within(footer).queryByRole("alert")).toBeNull();
    expect(invoke).toHaveBeenCalledTimes(2);
  });

  it("keeps the game download screen hidden outside developer mode", async () => {
    invoke.mockResolvedValue("1.2.3");
    render(<App devMode={false} />);
    await screen.findByTestId("app-version");
    expect(screen.queryByRole("heading", { name: "Get the game" })).toBeNull();
    expect(invoke).not.toHaveBeenCalledWith("versions_remote", expect.anything());
    expect(invoke).not.toHaveBeenCalledWith("google_status");
  });

  it("shows the game download screen in developer mode", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "app_version") return "1.2.3";
      if (command === "google_status") return { state: "signed_out" };
      return [];
    });
    render(<App devMode />);
    const main = screen.getByRole("main");
    expect(await within(main).findByRole("heading", { name: "Get the game" })).toBeInTheDocument();
    expect(await within(main).findByRole("button", { name: "Sign in with Google" })).toBeInTheDocument();
    expect(await within(screen.getByRole("contentinfo")).findByTestId("app-version")).toHaveTextContent("v1.2.3");
    expect(invoke).toHaveBeenCalledWith("versions_remote", { all: false });
  });
});
