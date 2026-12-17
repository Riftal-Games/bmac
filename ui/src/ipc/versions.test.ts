import { beforeEach, describe, expect, it, vi } from "vitest";
import { versionsDownload, versionsDownloadCancel, type DownloadEvent } from "./versions";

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

describe("versions download wrappers", () => {
  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  it("passes the name and a channel, and hands on each event in the UI's shape", async () => {
    const events: DownloadEvent[] = [];
    let finish: () => void = () => {};
    invoke.mockReturnValue(new Promise<null>((resolve) => (finish = () => resolve(null))));

    const download = versionsDownload("1.21.72.01", (event) => events.push(event));
    const [channel] = channels;
    expect(invoke).toHaveBeenCalledWith("versions_download", { name: "1.21.72.01", onEvent: channel });

    channel!.onmessage({ event: "started" });
    channel!.onmessage({ event: "progress", file: "base.apk", done: 0, total: 200, url: "https://secret" });
    channel!.onmessage({ event: "extracting" });
    channel!.onmessage({ event: "finished", path: "/data/versions/1.21.72.01", apks_left: 2 });
    finish();
    await download;

    expect(events).toEqual([
      { event: "started" },
      { event: "progress", file: "base.apk", done: 0, total: 200 },
      { event: "extracting" },
      { event: "finished", path: "/data/versions/1.21.72.01", apksLeft: 2 },
    ]);
  });

  it("reads a failure kind outside the contract as unknown, and drops events it cannot read", async () => {
    const events: DownloadEvent[] = [];
    invoke.mockResolvedValue(null);

    await versionsDownload("1.21.72.01", (event) => events.push(event));
    channels[0]!.onmessage({ event: "failed", kind: "disk_on_fire" });
    channels[0]!.onmessage({ event: "failed", kind: "no_space" });
    channels[0]!.onmessage({ event: "progress", file: "base.apk", done: "lots" });
    channels[0]!.onmessage({ event: "teleported" });

    expect(events).toEqual([
      { event: "failed", kind: "unknown" },
      { event: "failed", kind: "no_space" },
    ]);
  });

  it("rejects with busy while another download runs", async () => {
    invoke.mockRejectedValue("busy");
    await expect(versionsDownload("1.21.72.01", () => {})).rejects.toBe("busy");
  });

  it("rejects with unknown for an error outside the contract, without passing its text on", async () => {
    invoke.mockRejectedValue("thread 'main' panicked at /Users/someone/src/download.rs");
    await expect(versionsDownload("1.21.72.01", () => {})).rejects.toBe("unknown");
  });

  it("asks the backend to cancel the named download", async () => {
    invoke.mockResolvedValue(true);
    await expect(versionsDownloadCancel("1.21.72.01")).resolves.toBe(true);
    expect(invoke).toHaveBeenCalledWith("versions_download_cancel", { name: "1.21.72.01" });
  });
});
