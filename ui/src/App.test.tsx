import { render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

describe("App", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("shows the version reported by the backend", async () => {
    invoke.mockResolvedValue("1.2.3");
    render(<App />);
    expect(await screen.findByTestId("app-version")).toHaveTextContent("v1.2.3");
    expect(invoke).toHaveBeenCalledWith("app_version");
  });

  it("shows an error when the backend call fails", async () => {
    invoke.mockRejectedValue(new Error("no backend"));
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Backend unavailable");
  });
});
