import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useDownload } from "./useDownload";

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

describe("useDownload's forget", () => {
  beforeEach(() => {
    channels.length = 0;
    invoke.mockReset();
    invoke.mockReturnValue(new Promise(() => {}));
  });

  it("drops how the named version's download ended, and no other", () => {
    const { result } = renderHook(useDownload);
    act(() => result.current.start("1.21.72.01"));
    act(() => channels[0]!.onmessage({ event: "finished" }));

    act(() => result.current.forget("1.21.80.03"));
    expect(result.current.state).toEqual({ status: "finished", name: "1.21.72.01" });

    act(() => result.current.forget("1.21.72.01"));
    expect(result.current.state).toEqual({ status: "idle" });
  });

  it("leaves a running download alone", () => {
    const { result } = renderHook(useDownload);
    act(() => result.current.start("1.21.72.01"));

    act(() => result.current.forget("1.21.72.01"));

    expect(result.current.state).toMatchObject({ status: "running", name: "1.21.72.01" });
  });
});
