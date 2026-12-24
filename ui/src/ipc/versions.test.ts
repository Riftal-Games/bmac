import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  versionsDelete,
  versionsDownload,
  versionsDownloadCancel,
  versionsImport,
  versionsImportApks,
  versionsInstalled,
  type DownloadEvent,
} from "./versions";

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
    channel!.onmessage({ event: "planned", files: 12, total: 770_000_000 });
    channel!.onmessage({ event: "progress", file: "base.apk", done: 0, total: 200, url: "https://secret" });
    channel!.onmessage({ event: "extracting" });
    channel!.onmessage({ event: "finished", path: "/data/versions/1.21.72.01", apks_left: 2 });
    finish();
    await download;

    expect(events).toEqual([
      { event: "started" },
      { event: "planned", files: 12, total: 770_000_000 },
      { event: "progress", file: "base.apk", done: 0, total: 200 },
      { event: "extracting" },
      { event: "finished" },
    ]);
    expect(JSON.stringify(events)).not.toContain("/data");
  });

  it("reads finished without a path, and drops a planned event it cannot read", async () => {
    const events: DownloadEvent[] = [];
    invoke.mockResolvedValue(null);

    await versionsDownload("1.21.72.01", (event) => events.push(event));
    channels[0]!.onmessage({ event: "planned", files: 3 });
    channels[0]!.onmessage({ event: "planned", files: "12", total: 770 });
    channels[0]!.onmessage({ event: "finished", apks_left: 0 });

    expect(events).toEqual([{ event: "finished" }]);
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

describe("versionsInstalled", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("returns the installed names, newest first as the backend sends them, and nothing else", async () => {
    invoke.mockResolvedValue([
      { name: "1.21.80.03", path: "/Users/someone/Library/Application Support/bmac/versions/1.21.80.03" },
      { name: "1.21.72.01" },
    ]);

    const names = await versionsInstalled();

    expect(invoke).toHaveBeenCalledWith("versions_installed");
    expect(names).toEqual(["1.21.80.03", "1.21.72.01"]);
    expect(JSON.stringify(names)).not.toContain("someone");
  });

  it("drops entries without a string name", async () => {
    invoke.mockResolvedValue([{ name: 12172 }, null, "1.21.60.10", {}, { name: "1.21.72.01" }]);
    await expect(versionsInstalled()).resolves.toEqual(["1.21.72.01"]);
  });

  it("rejects with unknown when the answer is not a list", async () => {
    invoke.mockResolvedValue({ versions: [{ name: "1.21.72.01" }] });
    await expect(versionsInstalled()).rejects.toBe("unknown");
  });

  it("rejects with the backend's disk kind, and unknown for anything else without passing its text on", async () => {
    invoke.mockRejectedValueOnce("disk");
    await expect(versionsInstalled()).rejects.toBe("disk");

    invoke.mockRejectedValueOnce("permission denied: /Users/someone/Library/Application Support/bmac");
    await expect(versionsInstalled()).rejects.toBe("unknown");
  });
});

describe("versionsDelete", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("asks the backend to delete the version by name", async () => {
    invoke.mockResolvedValue(null);

    await expect(versionsDelete("1.21.72.01")).resolves.toBeUndefined();

    expect(invoke.mock.calls).toEqual([["versions_delete", { name: "1.21.72.01" }]]);
  });

  it.each(["forbidden", "bad_name", "unknown_version", "playing", "busy", "folder_unwritable", "disk", "internal"])(
    "rejects with the kind %s",
    async (kind) => {
      invoke.mockRejectedValue(kind);
      await expect(versionsDelete("1.21.72.01")).rejects.toBe(kind);
    },
  );

  it("reads anything outside the contract as unknown, never passing its text on", async () => {
    invoke.mockRejectedValue("could not delete /data/bmac/versions/1.21.72.01");
    await expect(versionsDelete("1.21.72.01")).rejects.toBe("unknown");
  });
});

describe("versionsImport", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("sends no arguments and resolves to the imported version's name", async () => {
    invoke.mockResolvedValue({ name: "1.21.72.01", path: "/somewhere" });

    await expect(versionsImport()).resolves.toBe("1.21.72.01");
    expect(invoke.mock.calls).toEqual([["versions_import"]]);
  });

  it("resolves to null for a cancelled panel", async () => {
    invoke.mockResolvedValue(null);

    await expect(versionsImport()).resolves.toBeNull();
  });

  it.each([
    "forbidden",
    "busy",
    "not_a_version",
    "already_installed",
    "no_space",
    "folder_unwritable",
    "disk",
    "changed",
    "uncopyable",
    "too_large",
    "own_folder",
    "internal",
  ])("rejects with %s", async (kind) => {
    invoke.mockRejectedValue(kind);

    await expect(versionsImport()).rejects.toBe(kind);
  });

  it("rejects with unknown for anything else, a malformed answer included", async () => {
    invoke.mockRejectedValueOnce("could not read /Users/someone").mockResolvedValueOnce({});

    await expect(versionsImport()).rejects.toBe("unknown");
    await expect(versionsImport()).rejects.toBe("unknown");
  });
});

describe("versionsImportApks", () => {
  // Braces: a function returned from a hook runs as its teardown.
  beforeEach(() => {
    invoke.mockReset();
  });

  it("resolves to the imported version's name, and null when the panel is cancelled", async () => {
    invoke.mockResolvedValueOnce({ name: "1.21.72.01" }).mockResolvedValueOnce(null);

    await expect(versionsImportApks()).resolves.toBe("1.21.72.01");
    await expect(versionsImportApks()).resolves.toBeNull();
    expect(invoke.mock.calls).toEqual([["versions_import_apks"], ["versions_import_apks"]]);
  });

  it.each(["not_signed_in", "terms_changed", "mixed_apks", "not_genuine", "network", "busy"])(
    "rejects with %s and no file",
    async (kind) => {
      invoke.mockRejectedValue({ kind, file: "/Users/someone/base.apk" });

      await expect(versionsImportApks()).rejects.toEqual({ kind, file: null });
    },
  );

  it.each(["base.apk", "split_install_pack.apk", `split_${"a".repeat(64)}.apk`])(
    "names the missing file %s",
    async (file) => {
      invoke.mockRejectedValue({ kind: "missing_apk", file });

      await expect(versionsImportApks()).rejects.toEqual({ kind: "missing_apk", file });
    },
  );

  it.each([
    ["an unknown kind", { kind: "exploded", file: null }],
    ["a plain string", "busy"],
    ["nothing", null],
    ["no file for a missing APK", { kind: "missing_apk" }],
    ["a null file", { kind: "missing_apk", file: null }],
    ["a path as the file", { kind: "missing_apk", file: "/Users/someone/base.apk" }],
    ["a file that is no APK", { kind: "missing_apk", file: "notes.txt" }],
    ["a file name too long to be a split's", { kind: "missing_apk", file: `${"a".repeat(80)}.apk` }],
    ["a number as the file", { kind: "missing_apk", file: 1 }],
  ])("rejects with unknown for %s", async (_, wire) => {
    invoke.mockRejectedValue(wire);

    await expect(versionsImportApks()).rejects.toEqual({ kind: "unknown", file: null });
  });

  it("rejects with unknown for an answer without a name", async () => {
    invoke.mockResolvedValue({});

    await expect(versionsImportApks()).rejects.toEqual({ kind: "unknown", file: null });
  });
});
