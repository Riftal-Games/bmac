import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useInstalledVersions } from "./useInstalledVersions";
import { useProfiles } from "./useProfiles";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const first = [{ id: "p1", name: "Default", version: null, window: null }];
const second = [...first, { id: "p2", name: "Survival", version: "1.21.72.01", window: null }];

describe("useProfiles", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("keeps the current list on screen while a refetch runs, then shows the new one", async () => {
    let answer: (value: unknown) => void = () => {};
    invoke.mockResolvedValueOnce(first).mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
    const { result } = renderHook(() => useProfiles());
    await waitFor(() => expect(result.current.state).toEqual({ status: "ready", value: first }));

    act(() => result.current.refetch());

    expect(result.current.state).toEqual({ status: "ready", value: first });
    await act(async () => answer(second));
    expect(result.current.state).toEqual({ status: "ready", value: second });
    expect(invoke).toHaveBeenCalledWith("profiles_list");
  });

  it("drops an answer that a newer request has overtaken", async () => {
    let late: (value: unknown) => void = () => {};
    invoke.mockImplementationOnce(() => new Promise((resolve) => (late = resolve))).mockResolvedValueOnce(second);
    const { result } = renderHook(() => useProfiles());

    act(() => result.current.retry());
    await waitFor(() => expect(result.current.state).toEqual({ status: "ready", value: second }));
    await act(async () => late(first));

    expect(result.current.state).toEqual({ status: "ready", value: second });
  });

  it("reports the error kind, and goes back to loading on retry", async () => {
    invoke.mockRejectedValueOnce("disk").mockImplementationOnce(() => new Promise(() => {}));
    const { result } = renderHook(() => useProfiles());
    await waitFor(() => expect(result.current.state).toEqual({ status: "error", kind: "disk" }));

    act(() => result.current.retry());

    expect(result.current.state).toEqual({ status: "loading" });
  });
});

describe("useInstalledVersions", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("lists the installed names", async () => {
    invoke.mockResolvedValueOnce([{ name: "1.21.80.03" }, { name: "1.21.72.01" }]);
    const { result } = renderHook(() => useInstalledVersions());
    await waitFor(() =>
      expect(result.current.state).toEqual({ status: "ready", value: ["1.21.80.03", "1.21.72.01"] }),
    );
    expect(invoke).toHaveBeenCalledWith("versions_installed");
  });
});
