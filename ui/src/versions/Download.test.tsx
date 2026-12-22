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
  installed = () => [],
}: {
  setup?: Setup | (() => Promise<unknown>);
  download?: () => Promise<unknown>;
  installed?: () => { name: string }[];
} = {}) {
  invoke.mockImplementation((command: string) => {
    if (command === "google_status") return Promise.resolve({ state: "signed_in", email: "player@example.com" });
    if (command === "google_setup") return typeof setup === "function" ? setup() : Promise.resolve(setup);
    if (command === "profiles_list") return Promise.resolve(profiles);
    if (command === "versions_installed") return Promise.resolve(installed());
    if (command === "versions_remote") return Promise.resolve(versions);
    if (command === "versions_download") return download();
    if (command === "versions_download_cancel") return Promise.resolve(true);
    if (command === "game_check") return Promise.resolve({ state: "ready" });
    if (command === "content_worlds") return Promise.resolve([]);
    if (command === "content_packs") return Promise.resolve([]);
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

  const bar = () => within(pane()).getByRole("progressbar", { name: "Downloading 1.21.72.01" });
  const card = () => within(pane()).getByTestId("download-card");

  it("replaces the main action with one bar over the planned total, and announces the start once", async () => {
    backend();
    await startDownload();
    expect(calls("versions_download")).toEqual([["versions_download", { name: "1.21.72.01", onEvent: channels[0] }]]);
    expect(announcer()).toHaveTextContent("Downloading 1.21.72.01.");

    send({ event: "planned", files: 12, total: 770_000_000 });
    send({ event: "progress", file: "base.apk", done: 0, total: 90_000_000 });
    send({ event: "progress", file: "base.apk", done: 90_000_000, total: 90_000_000 });
    send({ event: "progress", file: "split_install_pack.apk", done: 30_000_000, total: 677_000_000 });

    expect(within(pane()).getAllByRole("progressbar")).toHaveLength(1);
    expect(bar()).toHaveAttribute("aria-valuenow", "15");
    expect(bar()).toHaveAttribute("aria-valuemin", "0");
    expect(bar()).toHaveAttribute("aria-valuemax", "100");
    expect(bar()).toHaveAttribute("aria-valuetext", "120 MB of 770 MB");
    expect(card()).toHaveTextContent("Downloading 1.21.72.01");
    expect(card()).toHaveTextContent("120 MB of 770 MB");
    expect(card()).toHaveTextContent("Asset pack");
    expect(within(card()).queryByText("Game")).toBeNull();
    expect(within(pane()).queryByRole("button", { name: /^Download/ })).toBeNull();
    expect(screen.queryByTestId("profile-version")).toBeNull();
    expect(announcer()).toHaveTextContent("Downloading 1.21.72.01.");
  });

  it("names the file being fetched now, changing as the files change", async () => {
    backend();
    await startDownload();
    send({ event: "planned", files: 3, total: 300 });

    send({ event: "progress", file: "base.apk", done: 0, total: 100 });
    expect(within(card()).getByText("Game")).toBeInTheDocument();

    send({ event: "progress", file: "split_config.arm64_v8a.apk", done: 0, total: 100 });
    expect(within(card()).getByText("Game")).toBeInTheDocument();
    expect(card()).not.toHaveTextContent("split_config");

    send({ event: "progress", file: "split_install_pack.apk", done: 0, total: 100 });
    expect(within(card()).getByText("Asset pack")).toBeInTheDocument();
    expect(within(card()).queryByText("Game")).toBeNull();
  });

  it("shows no per-file rows, open or behind a toggle, however many files report", async () => {
    backend();
    await startDownload();
    send({ event: "planned", files: 13, total: 1_300 });
    for (let index = 0; index < 13; index += 1) {
      send({ event: "progress", file: `split_${index}.apk`, done: 50, total: 100 });
    }

    expect(within(pane()).getAllByRole("progressbar")).toHaveLength(1);
    expect(bar()).toHaveAttribute("aria-valuenow", "50");
    expect(within(pane()).queryByRole("button", { name: /Details/ })).toBeNull();
    expect(within(pane()).queryByText("split_0")).toBeNull();
  });

  it("shows a busy bar with the known files' bytes without a planned event, since there is no measured total", async () => {
    backend();
    await startDownload();

    send({ event: "progress", file: "base.apk", done: 90_000_000, total: 90_000_000 });
    expect(bar()).not.toHaveAttribute("aria-valuenow");
    expect(bar()).not.toHaveAttribute("aria-valuetext");
    expect(card()).toHaveTextContent("90 MB of 90 MB");
    expect(within(card()).getByText("Game")).toBeInTheDocument();

    send({ event: "progress", file: "split_install_pack.apk", done: 0, total: 677_000_000 });
    expect(bar()).not.toHaveAttribute("aria-valuenow");
    expect(card()).toHaveTextContent("90 MB of 767 MB");
  });

  it("switches to the measured bar once a late plan arrives", async () => {
    backend();
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 90_000_000, total: 90_000_000 });
    expect(bar()).not.toHaveAttribute("aria-valuenow");

    send({ event: "planned", files: 2, total: 900_000_000 });

    expect(bar()).toHaveAttribute("aria-valuenow", "10");
    expect(bar()).toHaveAttribute("aria-valuetext", "90 MB of 900 MB");
  });

  it("never moves a measured bar back, should the files outgrow the plan", async () => {
    backend();
    await startDownload();
    send({ event: "planned", files: 2, total: 300_000_000 });
    send({ event: "progress", file: "base.apk", done: 200_000_000, total: 200_000_000 });
    expect(bar()).toHaveAttribute("aria-valuenow", "66");

    // The files now count 400 MB against a 300 MB plan, which alone would pull the bar back to 50%.
    send({ event: "progress", file: "split_install_pack.apk", done: 0, total: 200_000_000 });
    expect(bar()).toHaveAttribute("aria-valuenow", "66");
    expect(bar()).toHaveAttribute("aria-valuetext", "200 MB of 400 MB");

    send({ event: "progress", file: "split_install_pack.apk", done: 120_000_000, total: 200_000_000 });
    expect(bar()).toHaveAttribute("aria-valuenow", "80");
  });

  it("keeps a measured bar where it was when a late plan raises the total", async () => {
    backend();
    await startDownload();
    send({ event: "planned", files: 1, total: 100_000_000 });
    send({ event: "progress", file: "base.apk", done: 40_000_000, total: 100_000_000 });
    expect(bar()).toHaveAttribute("aria-valuenow", "40");

    send({ event: "planned", files: 2, total: 800_000_000 });

    expect(bar()).toHaveAttribute("aria-valuenow", "40");
    expect(bar()).toHaveAttribute("aria-valuetext", "40 MB of 800 MB");
  });

  it("names a recipe version's launch files with one label and adds their bytes into the one bar", async () => {
    backend();
    await startDownload();
    send({ event: "planned", files: 5, total: 250_000_000 });

    send({ event: "progress", file: "base.apk", done: 200_000_000, total: 200_000_000 });
    send({ event: "progress", file: "playfab", done: 30_000_000, total: 30_000_000 });
    send({ event: "progress", file: "graphics", done: 5_000_000, total: 10_000_000 });

    expect(within(pane()).getAllByRole("progressbar")).toHaveLength(1);
    expect(bar()).toHaveAttribute("aria-valuetext", "235 MB of 250 MB");
    expect(within(card()).getByText("Other files")).toBeInTheDocument();
    for (const id of ["playfab", "graphics", "mod", "libmaesdk"]) {
      expect(screen.queryByText(id)).toBeNull();
    }
  });

  it("names a launch-file source it doesn't know as it is", async () => {
    backend();
    await startDownload();

    send({ event: "progress", file: "shaders", done: 3_000_000, total: 4_000_000 });

    expect(within(card()).getByText("shaders")).toBeInTheDocument();
  });

  it("shows a busy bar and Cancel, and no byte count, until the plan or a file reports", async () => {
    backend();
    await startDownload();

    expect(bar()).not.toHaveAttribute("aria-valuenow");
    expect(card()).not.toHaveTextContent(/ of /);
    expect(within(pane()).getByRole("button", { name: "Cancel download" })).toBeInTheDocument();
  });

  it("moves focus from the pressed Download to Cancel, and back to the main action after a cancel", async () => {
    backend();
    await ready();
    await userEvent.click(mainButton("Download"));
    send({ event: "started" });

    expect(within(pane()).getByRole("button", { name: "Cancel download" })).toHaveFocus();

    await userEvent.click(mainButton("Cancel download"));
    send({ event: "cancelled" });

    expect(await findMainButton("Download")).toHaveFocus();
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

  it("shows unpacking as its own busy bar without a Cancel button, since an unpacking download always finishes", async () => {
    backend();
    await startDownload();
    send({ event: "planned", files: 1, total: 200 });
    send({ event: "progress", file: "base.apk", done: 200, total: 200 });
    expect(bar()).toHaveAttribute("aria-valuenow", "100");
    send({ event: "extracting" });

    expect(within(pane()).getAllByRole("progressbar")).toHaveLength(1);
    expect(bar()).not.toHaveAttribute("aria-valuenow");
    expect(bar()).not.toHaveAttribute("aria-valuetext");
    expect(card()).not.toHaveTextContent(/ of /);
    expect(within(pane()).queryByRole("button", { name: /Cancel/ })).toBeNull();
    // Cancel had focus and went with the unpacking, so the card holds it.
    expect(card()).toHaveFocus();
  });

  it("goes back to the measured bar and Cancel when launch files follow the unpacking", async () => {
    backend();
    await startDownload();
    send({ event: "planned", files: 2, total: 300_000_000 });
    send({ event: "progress", file: "base.apk", done: 200_000_000, total: 200_000_000 });
    send({ event: "extracting" });

    send({ event: "progress", file: "playfab", done: 0, total: 100_000_000 });

    expect(bar()).toHaveAttribute("aria-valuenow", "66");
    expect(bar()).toHaveAttribute("aria-valuetext", "200 MB of 300 MB");
    expect(within(card()).getByText("Other files")).toBeInTheDocument();
    expect(within(pane()).getByRole("button", { name: "Cancel download" })).toBeInTheDocument();
  });

  it("announces a finished download and shows Play, with no path, Copy path or leftover-APK note", async () => {
    let installed: { name: string }[] = [];
    backend({ installed: () => installed });
    await startDownload();
    send({ event: "extracting" });
    installed = [{ name: "1.21.72.01" }];
    send({ event: "finished", apks_left: 2 });

    expect(announcer()).toHaveTextContent("1.21.72.01 is downloaded.");
    expect(await findMainButton("Play")).toHaveFocus();
    expect(screen.queryByText(/\/data\/bmac/)).toBeNull();
    expect(screen.queryByRole("button", { name: /Copy path/ })).toBeNull();
    expect(screen.queryByText(/Downloaded/)).toBeNull();
    expect(screen.queryByText(/could not be deleted/)).toBeNull();
    expect(screen.queryByTestId("download-card")).toBeNull();
    expect(within(pane()).queryByRole("progressbar")).toBeNull();
  });

  it("cancels the running download by name, and offers Download again", async () => {
    backend();
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 10, total: 200 });

    await userEvent.click(mainButton("Cancel download"));

    expect(calls("versions_download_cancel")).toEqual([["versions_download_cancel", { name: "1.21.72.01" }]]);
    expect(within(pane()).getByRole("button", { name: /Cancelling/ })).toHaveAttribute("aria-disabled", "true");

    send({ event: "cancelled" });

    expect(announcer()).toHaveTextContent("The download of 1.21.72.01 was cancelled.");
    expect(within(pane()).queryByRole("progressbar")).toBeNull();
    expect(within(pane()).queryByRole("alert")).toBeNull();
    expect(mainButton("Download")).not.toHaveAttribute("aria-disabled");
    expect(screen.getByTestId("profile-version")).toBeInTheDocument();
  });

  const failures: [string, string][] = [
    ["no_space", "Not enough disk space"],
    ["network", "Connection problem"],
    ["timed_out", "The download took too long"],
    ["refused", "The download was refused"],
    ["check_failed", "A file didn't download correctly"],
    ["not_signed_in", "Not signed in to Google Play"],
    ["unknown_version", "This version isn't in the list any more"],
    ["not_offered", "Google Play doesn't offer this version"],
    ["busy", "Another download is running"],
    ["folder_unwritable", "Couldn't save the files"],
    ["internal", "The download stopped unexpectedly"],
    ["unknown", "The download didn't finish"],
  ];

  it.each(failures)("says why a %s failure happened in one line, and retries from the main action", async (kind, title) => {
    backend();
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 10, total: 200 });
    send({ event: "failed", kind });

    const alert = await within(pane()).findByRole("alert");
    expect(alert).toHaveTextContent(downloadFailureLines[kind as keyof typeof downloadFailureLines]);
    expect(announcer()).toHaveTextContent(`1.21.72.01 didn't download. ${title}.`);
    expect(within(pane()).queryByRole("progressbar")).toBeNull();
    expect(within(pane()).queryByRole("button", { name: "Download" })).toBeNull();

    await userEvent.click(mainButton("Retry"));

    expect(calls("versions_download")).toHaveLength(2);
    expect(calls("versions_download")[1]![1]).toMatchObject({ name: "1.21.72.01" });
  });

  it("explains a download the backend refuses at once as busy", async () => {
    backend({ download: () => Promise.reject("busy") });
    await ready();
    await userEvent.click(mainButton("Download"));

    expect(await within(pane()).findByRole("alert")).toHaveTextContent("Wait for the other download to finish.");
    expect(mainButton("Retry")).not.toHaveAttribute("aria-disabled");
  });

  it("ends as an internal failure when the backend returns without a last event", async () => {
    const { download, end } = resolvable();
    backend({ download });
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 10, total: 200 });

    vi.useFakeTimers();
    await end();
    expect(bar()).toBeInTheDocument();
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
    send({ event: "finished", apks_left: 0 });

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
