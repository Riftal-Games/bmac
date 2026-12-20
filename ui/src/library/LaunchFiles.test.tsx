import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { OTHER_FILES } from "../versions/downloadText";
import { Library } from "./Library";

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

const profiles = [{ id: "p1", name: "Survival", version: "1.26.71.1" }];

function backend({
  check,
  launch = () => new Promise(() => {}),
}: {
  check: () => Promise<unknown>;
  launch?: () => Promise<unknown>;
}) {
  invoke.mockImplementation((command: string) => {
    switch (command) {
      case "google_status":
        return Promise.resolve({ state: "signed_in", email: "player@example.com" });
      case "google_setup":
        return Promise.resolve({ state: "not_required" });
      case "profiles_list":
        return Promise.resolve(profiles);
      case "versions_installed":
        return Promise.resolve([{ name: "1.26.71.1" }]);
      case "versions_remote":
        return Promise.resolve([]);
      case "versions_download":
        return new Promise(() => {});
      case "versions_download_cancel":
        return Promise.resolve(true);
      case "game_check":
        return check();
      case "game_launch":
        return launch();
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
}

const main = () => screen.getByTestId("profile-pane");
const mainButton = (name: string) => within(main()).getByRole("button", { name });
const findMainButton = (name: string) => within(main()).findByRole("button", { name });
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);
const send = (message: object) => act(() => channels.at(-1)!.onmessage(message));

async function enabledDownload() {
  const download = await findMainButton("Download");
  await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
  return download;
}

describe("An installed version whose launch files are missing", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  it.each(["files_missing", "files_wrong"])("offers Download, not the greyed Play, for %s", async (state) => {
    backend({ check: async () => ({ state }) });
    render(<Library />);

    const download = await enabledDownload();

    expect(download).not.toHaveAccessibleDescription();
    expect(within(main()).queryByRole("button", { name: "Play" })).toBeNull();
  });

  it("downloads that version and shows the download running in the header", async () => {
    backend({ check: async () => ({ state: "files_missing" }) });
    render(<Library />);

    await userEvent.click(await enabledDownload());
    send({ event: "started" });
    send({ event: "planned", files: 1, total: 100 });
    send({ event: "progress", file: "graphics", done: 30, total: 100 });

    expect(calls("versions_download")).toEqual([["versions_download", { name: "1.26.71.1", onEvent: channels[0] }]]);
    const card = within(main()).getByTestId("download-card");
    expect(within(card).getByText(OTHER_FILES)).toBeInTheDocument();
    expect(within(main()).getByRole("progressbar", { name: "Downloading 1.26.71.1" })).toHaveAttribute(
      "aria-valuenow",
      "30",
    );
    expect(mainButton("Cancel download")).toBeEnabled();
    expect(within(main()).queryByRole("button", { name: "Play" })).toBeNull();
  });

  it("checks the game again once the download finishes, and turns on Play when the check is ready", async () => {
    let state = "files_missing";
    backend({ check: async () => ({ state }) });
    render(<Library />);
    await userEvent.click(await enabledDownload());
    send({ event: "started" });
    const checks = calls("game_check").length;

    state = "ready";
    send({ event: "finished", path: "/data/versions/1.26.71.1", apks_left: 0 });

    await vi.waitFor(() => expect(calls("game_check").length).toBeGreaterThan(checks));
    const play = await findMainButton("Play");
    await vi.waitFor(() => expect(play).not.toHaveAttribute("aria-disabled"));
    expect(within(main()).queryByRole("button", { name: "Download" })).toBeNull();
  });

  it("offers Download again when the check after the download still finds a file missing", async () => {
    backend({ check: async () => ({ state: "files_missing" }) });
    render(<Library />);
    await userEvent.click(await enabledDownload());
    send({ event: "started" });
    const checks = calls("game_check").length;

    send({ event: "finished", path: "/data/versions/1.26.71.1", apks_left: 0 });

    await vi.waitFor(() => expect(calls("game_check").length).toBeGreaterThan(checks));
    await enabledDownload();
    expect(within(main()).queryByRole("button", { name: "Play" })).toBeNull();
  });

  it.each(["files_missing", "files_wrong"])("turns Play into Download when the launch is refused with %s", async (kind) => {
    // The check passed before a file went missing; the launch finds it, and so does every check after it.
    let state = "ready";
    backend({
      check: async () => ({ state }),
      launch: async () => {
        state = kind;
        return Promise.reject(kind);
      },
    });
    render(<Library />);
    const play = await findMainButton("Play");
    await vi.waitFor(() => expect(play).not.toHaveAttribute("aria-disabled"));

    await userEvent.click(play);

    await enabledDownload();
    expect(within(main()).queryByRole("button", { name: "Play" })).toBeNull();
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(calls("game_launch")).toHaveLength(1);
  });

  it("shows a failed download's line and Retry, not Play", async () => {
    backend({ check: async () => ({ state: "files_missing" }) });
    render(<Library />);
    await userEvent.click(await enabledDownload());
    send({ event: "failed", kind: "check_failed" });

    const alert = await within(main()).findByRole("alert");
    expect(alert).toHaveTextContent(/^Download failed\. Try again\.$/);
    expect(within(main()).queryByRole("button", { name: "Play" })).toBeNull();

    await userEvent.click(mainButton("Retry"));
    expect(calls("versions_download")).toHaveLength(2);
  });
});
