import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Library } from "../library/Library";
import { downloadFailureLines } from "../library/profileText";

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

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative builds", version: "1.21.70.03" },
];

const versions = [
  { name: "1.21.72.01", code: 972107201, beta: false, runs_on_this_mac: true },
  { name: "1.21.70.03", code: 972107003, beta: false, runs_on_this_mac: true },
];

type Setup = { state: "not_required" } | { state: "required"; content: string };

function backend({
  setup = { state: "not_required" },
  download = () => new Promise(() => {}),
}: { setup?: Setup | (() => Promise<unknown>); download?: () => Promise<unknown> } = {}) {
  invoke.mockImplementation((command: string) => {
    if (command === "google_status") return Promise.resolve({ state: "signed_in", email: "player@example.com" });
    if (command === "google_setup") return typeof setup === "function" ? setup() : Promise.resolve(setup);
    if (command === "profiles_list") return Promise.resolve(profiles);
    if (command === "versions_installed") return Promise.resolve([]);
    if (command === "versions_remote") return Promise.resolve(versions);
    if (command === "versions_download") return download();
    if (command === "versions_download_cancel") return Promise.resolve(true);
    if (command === "game_check") return Promise.resolve({ state: "engine_missing" });
    throw new Error(`unexpected command ${command}`);
  });
}

function send(message: object) {
  act(() => channels.at(-1)!.onmessage(message));
}

const pane = () => screen.getByTestId("profile-pane");
const mainButton = (name: string) => within(pane()).getByRole("button", { name });
const findMainButton = (name: string) => within(pane()).findByRole("button", { name });
const sidebarItem = (name: string) =>
  within(screen.getByRole("navigation", { name: "Library" })).getByRole("button", { name });

function calls(command: string) {
  return invoke.mock.calls.filter(([called]) => called === command);
}

// The frame's single live region for downloads.
function announcer() {
  return screen.getByTestId("download-announcer");
}

/** The first profile's header, once its Download is on. */
async function ready() {
  const view = render(<Library />);
  const download = await findMainButton("Download");
  await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
  return view;
}

async function startDownload() {
  const view = await ready();
  await userEvent.click(mainButton("Download"));
  send({ event: "started" });
  return view;
}

// A download whose `versions_download` call the test ends by hand, as the backend does after the last event.
function resolvable() {
  let end: () => void = () => {};
  const download = () => new Promise((resolve) => (end = () => resolve(null)));
  return { download, end: () => act(async () => end()) };
}

describe("Downloading a profile's version from its header", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows each file's progress, and announces the start once rather than on every tick", async () => {
    backend();
    await startDownload();
    expect(calls("versions_download")).toEqual([["versions_download", { name: "1.21.72.01", onEvent: channels[0] }]]);
    expect(announcer()).toHaveTextContent("Downloading 1.21.72.01.");

    send({ event: "progress", file: "base.apk", done: 0, total: 200_000_000 });
    send({ event: "progress", file: "base.apk", done: 50_000_000, total: 200_000_000 });
    send({ event: "progress", file: "split.apk", done: 0, total: 10_000_000 });

    const base = within(pane()).getByRole("progressbar", { name: "base.apk" });
    expect(base).toHaveAttribute("aria-valuenow", "25");
    expect(base).toHaveAttribute("aria-valuemin", "0");
    expect(base).toHaveAttribute("aria-valuemax", "100");
    expect(base).toHaveAttribute("aria-valuetext", "50 MB of 200 MB");
    expect(within(pane()).getByRole("progressbar", { name: "split.apk" })).toHaveAttribute("aria-valuenow", "0");
    expect(announcer()).toHaveTextContent("Downloading 1.21.72.01.");
  });

  it("shows a recipe version's launch files as one row of their summed bytes, updated in place", async () => {
    backend();
    await startDownload();

    send({ event: "progress", file: "base.apk", done: 0, total: 200_000_000 });
    send({ event: "progress", file: "playfab", done: 0, total: 30_000_000 });
    send({ event: "progress", file: "graphics", done: 0, total: 10_000_000 });
    send({ event: "progress", file: "mod", done: 0, total: 6_000_000 });
    send({ event: "progress", file: "libmaesdk", done: 0, total: 4_000_000 });
    send({ event: "progress", file: "playfab", done: 30_000_000, total: 30_000_000 });
    send({ event: "progress", file: "graphics", done: 5_000_000, total: 10_000_000 });

    const bars = within(pane()).getAllByRole("progressbar");
    expect(bars.map((bar) => bar.getAttribute("aria-label"))).toEqual(["base.apk", "Other files"]);
    const other = within(pane()).getByRole("progressbar", { name: "Other files" });
    expect(other).toHaveAttribute("aria-valuenow", "70");
    expect(other).toHaveAttribute("aria-valuetext", "35 MB of 50 MB");
    for (const id of ["playfab", "graphics", "mod", "libmaesdk"]) {
      expect(screen.queryByText(id)).toBeNull();
    }
  });

  it("gives a launch-file source the panel doesn't know its own row", async () => {
    backend();
    await startDownload();

    send({ event: "progress", file: "playfab", done: 1_000_000, total: 2_000_000 });
    send({ event: "progress", file: "shaders", done: 3_000_000, total: 4_000_000 });

    expect(within(pane()).getByRole("progressbar", { name: "Other files" })).toHaveAttribute("aria-valuenow", "50");
    expect(within(pane()).getByRole("progressbar", { name: "shaders" })).toHaveAttribute("aria-valuenow", "75");
  });

  it("runs one download at a time: another profile's Download is off while it runs", async () => {
    backend();
    await startDownload();

    await userEvent.click(sidebarItem("Creative builds"));

    const other = await findMainButton("Download");
    expect(other).toHaveAttribute("aria-disabled", "true");
    expect(other).toHaveAccessibleDescription("1.21.72.01 is downloading. One version downloads at a time.");
    expect(within(pane()).queryByRole("progressbar")).toBeNull();
    await userEvent.click(other);
    expect(calls("versions_download")).toHaveLength(1);
  });

  it("shows unpacking without a Cancel button, since an unpacking download always finishes", async () => {
    backend();
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 200, total: 200 });
    send({ event: "extracting" });

    const unpacking = within(pane()).getByRole("progressbar", { name: "Unpacking the game files" });
    expect(unpacking).not.toHaveAttribute("aria-valuenow");
    expect(within(pane()).queryByRole("button", { name: /Cancel/ })).toBeNull();
  });

  it("announces a finished download, and shows no path or Copy path", async () => {
    backend();
    await startDownload();
    send({ event: "extracting" });
    send({ event: "finished", path: "/data/bmac/versions/1.21.72.01", apks_left: 2 });

    expect(announcer()).toHaveTextContent("1.21.72.01 is downloaded.");
    expect(screen.queryByText(/\/data\/bmac/)).toBeNull();
    expect(screen.queryByRole("button", { name: /Copy path/ })).toBeNull();
    expect(screen.queryByText(/could not be deleted/)).toBeNull();
    expect(within(pane()).queryByRole("progressbar")).toBeNull();
  });

  it("cancels the running download by name, and offers Download again", async () => {
    backend();
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 10, total: 200 });

    await userEvent.click(mainButton("Cancel download"));

    expect(calls("versions_download_cancel")).toEqual([["versions_download_cancel", { name: "1.21.72.01" }]]);
    expect(within(pane()).getByRole("button", { name: /Cancelling/ })).toBeDisabled();

    send({ event: "cancelled" });

    expect(announcer()).toHaveTextContent("The download of 1.21.72.01 was cancelled.");
    expect(within(pane()).queryByRole("progressbar")).toBeNull();
    expect(within(pane()).queryByRole("alert")).toBeNull();
    expect(mainButton("Download")).not.toHaveAttribute("aria-disabled");
  });

  const failures: [string, string][] = [
    ["no_space", "Not enough disk space"],
    ["network", "Couldn't reach Google Play"],
    ["check_failed", "A downloaded file didn't check out"],
    ["not_signed_in", "Not signed in to Google Play"],
    ["unknown_version", "This version isn't in the list any more"],
    ["not_offered", "Google Play doesn't offer this version"],
    ["busy", "Another download is running"],
    ["folder_unwritable", "Couldn't save the files"],
    ["internal", "The download stopped unexpectedly"],
    ["unknown", "The download didn't finish"],
  ];

  it.each(failures)("says why a %s failure happened in one line, and downloads again", async (kind, title) => {
    backend();
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 10, total: 200 });
    send({ event: "failed", kind });

    const alert = await within(pane()).findByRole("alert");
    expect(alert).toHaveTextContent(downloadFailureLines[kind as keyof typeof downloadFailureLines]);
    expect(announcer()).toHaveTextContent(`1.21.72.01 didn't download. ${title}.`);
    expect(within(pane()).queryByRole("progressbar")).toBeNull();

    await userEvent.click(mainButton("Download"));

    expect(calls("versions_download")).toHaveLength(2);
    expect(calls("versions_download")[1]![1]).toMatchObject({ name: "1.21.72.01" });
  });

  it("explains a download the backend refuses at once as busy", async () => {
    backend({ download: () => Promise.reject("busy") });
    await ready();
    await userEvent.click(mainButton("Download"));

    expect(await within(pane()).findByRole("alert")).toHaveTextContent("Wait for the other download to finish.");
    expect(mainButton("Download")).not.toHaveAttribute("aria-disabled");
  });

  it("ends as an internal failure when the backend returns without a last event", async () => {
    const { download, end } = resolvable();
    backend({ download });
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 10, total: 200 });

    vi.useFakeTimers();
    await end();
    expect(within(pane()).getByRole("progressbar", { name: "base.apk" })).toBeInTheDocument();
    act(() => vi.advanceTimersByTime(5_000));

    expect(within(pane()).getByRole("alert")).toHaveTextContent(downloadFailureLines.internal);
    expect(announcer()).toHaveTextContent("1.21.72.01 didn't download. The download stopped unexpectedly.");
  });

  it("lets a last event that arrives after the backend returned replace the internal failure", async () => {
    const { download, end } = resolvable();
    backend({ download });
    await startDownload();

    vi.useFakeTimers();
    await end();
    act(() => vi.advanceTimersByTime(5_000));
    send({ event: "finished", path: "/data/bmac/versions/1.21.72.01", apks_left: 0 });

    expect(announcer()).toHaveTextContent("1.21.72.01 is downloaded.");
    expect(within(pane()).queryByRole("alert")).toBeNull();
  });

  it("keeps a last event that arrives just after the backend returned", async () => {
    const { download, end } = resolvable();
    backend({ download });
    await startDownload();

    vi.useFakeTimers();
    await end();
    send({ event: "cancelled" });
    act(() => vi.advanceTimersByTime(5_000));

    expect(announcer()).toHaveTextContent("The download of 1.21.72.01 was cancelled.");
    expect(within(pane()).queryByRole("alert")).toBeNull();
  });

  it("cancels a running download when the screen goes away", async () => {
    backend();
    const { unmount } = await startDownload();

    unmount();

    expect(calls("versions_download_cancel")).toEqual([["versions_download_cancel", { name: "1.21.72.01" }]]);
  });

  it("keeps Download off and busy while Google Play is being checked", async () => {
    backend({ setup: () => new Promise(() => {}) });
    render(<Library />);

    const download = await findMainButton("Download");
    await vi.waitFor(() => expect(download).toHaveAttribute("aria-busy", "true"));
    expect(download).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(download);
    expect(calls("versions_download")).toHaveLength(0);
  });

  it("starts one download for a fast double click", async () => {
    backend();
    await ready();
    const button = mainButton("Download");

    // Both clicks land before React re-renders, as a quick double click can.
    act(() => {
      button.click();
      button.click();
    });

    expect(calls("versions_download")).toHaveLength(1);
  });
});
