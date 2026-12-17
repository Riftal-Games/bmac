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
    render(<App />);
    const footer = screen.getByRole("contentinfo");
    expect(await within(footer).findByTestId("app-version")).toHaveTextContent("v1.2.3");
    expect(within(screen.getByRole("main")).queryByTestId("app-version")).toBeNull();
    expect(invoke).toHaveBeenCalledWith("app_version");
  });

  it("shows a loading state in the footer while the backend has not answered", () => {
    invoke.mockReturnValue(new Promise(() => {}));
    render(<App />);
    const footer = screen.getByRole("contentinfo");
    expect(within(footer).getByRole("status", { name: "Loading version" })).toBeInTheDocument();
    expect(within(footer).queryByTestId("app-version")).toBeNull();
  });

  it("shows an error in the footer when the backend call fails", async () => {
    invoke.mockRejectedValue(new Error("no backend"));
    render(<App />);
    const footer = screen.getByRole("contentinfo");
    expect(await within(footer).findByRole("alert")).toHaveTextContent("Backend unavailable");
    expect(within(footer).queryByTestId("app-version")).toBeNull();
  });

  it("retries the backend call from the error state", async () => {
    invoke.mockRejectedValueOnce(new Error("no backend")).mockResolvedValueOnce("1.2.3");
    render(<App />);
    const footer = screen.getByRole("contentinfo");
    await within(footer).findByRole("alert");

    await userEvent.click(within(footer).getByRole("button", { name: "Retry" }));

    expect(await within(footer).findByTestId("app-version")).toHaveTextContent("v1.2.3");
    expect(within(footer).queryByRole("alert")).toBeNull();
    expect(invoke).toHaveBeenCalledTimes(2);
  });
});
