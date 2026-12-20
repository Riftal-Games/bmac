import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Library } from "../library/Library";
import { rowDelay } from "./motion";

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

const versions = [
  { name: "1.21.72.01", code: 972107201, beta: false, runs_on_this_mac: true },
  { name: "1.21.70.03", code: 972107003, beta: false, runs_on_this_mac: true },
  { name: "1.16.40.02", code: 951604002, beta: false, runs_on_this_mac: false },
];

type Setup = { state: "not_required" } | { state: "required"; content: string };

function backend({
  account = { state: "signed_in", email: "player@example.com" },
  setup = { state: "not_required" },
  download = () => new Promise(() => {}),
}: { account?: object; setup?: Setup | (() => Promise<unknown>); download?: () => Promise<unknown> } = {}) {
  invoke.mockImplementation((command: string) => {
    if (command === "google_status") return Promise.resolve(account);
    if (command === "google_setup") return typeof setup === "function" ? setup() : Promise.resolve(setup);
    if (command === "versions_remote") return Promise.resolve(versions);
    if (command === "versions_download") return download();
    if (command === "versions_download_cancel") return Promise.resolve(true);
    if (command === "profiles_list" || command === "versions_installed") return Promise.resolve([]);
    throw new Error(`unexpected command ${command}`);
  });
}

function send(message: object) {
  act(() => channels.at(-1)!.onmessage(message));
}

function row(name: string) {
  return screen.getByText(name).closest("li")!;
}

function downloadButton(name: string) {
  return within(row(name)).getByRole("button", { name: `Download ${name}` });
}

function calls(command: string) {
  return invoke.mock.calls.filter(([called]) => called === command);
}

// The frame opens on the first profile; these tests start from Get the game, opened before Google answers anything.
function renderLibrary() {
  const view = render(<Library />);
  const nav = screen.getByRole("navigation", { name: "Library" });
  fireEvent.click(within(nav).getByRole("button", { name: "Get the game" }));
  return view;
}

// The list's single live region for downloads.
function announcer() {
  return screen.getByTestId("download-announcer");
}

async function ready() {
  const view = renderLibrary();
  await vi.waitFor(() => expect(downloadButton("1.21.72.01")).toBeEnabled());
  return view;
}

async function startDownload(name = "1.21.72.01") {
  const view = await ready();
  await userEvent.click(downloadButton(name));
  send({ event: "started" });
  return view;
}

// A download whose `versions_download` call the test ends by hand, as the backend does after the last event.
function resolvable() {
  let end: () => void = () => {};
  const download = () => new Promise((resolve) => (end = () => resolve(null)));
  return { download, end: () => act(async () => end()) };
}

describe("Downloading a game version", () => {
  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("offers Download only for versions that run on this Mac", async () => {
    backend();
    await ready();
    expect(downloadButton("1.21.70.03")).toBeEnabled();
    expect(within(row("1.16.40.02")).queryByRole("button")).toBeNull();
  });

  it("keeps Download off with a reason while signed out", async () => {
    backend({ account: { state: "signed_out" } });
    renderLibrary();

    const button = await vi.waitFor(() => downloadButton("1.21.72.01"));
    expect(button).toBeDisabled();
    expect(button).toHaveAccessibleDescription("Sign in to download.");
    await userEvent.click(button);
    expect(calls("versions_download")).toHaveLength(0);
  });

  it("keeps Download off with a reason while Google Play's terms wait, and never answers them", async () => {
    backend({ setup: { state: "required", content: "<p>Play terms</p>" } });
    renderLibrary();
    await userEvent.click(await screen.findByRole("button", { name: "Not now" }));

    await vi.waitFor(() =>
      expect(downloadButton("1.21.72.01")).toHaveAccessibleDescription(
        "Accept Google Play's terms to download",
      ),
    );
    expect(downloadButton("1.21.72.01")).toBeDisabled();
    expect(calls("google_accept_terms")).toHaveLength(0);
  });

  it("shows each file's progress, and announces the start once rather than on every tick", async () => {
    backend();
    await startDownload();
    expect(calls("versions_download")).toEqual([
      ["versions_download", { name: "1.21.72.01", onEvent: channels[0] }],
    ]);
    expect(announcer()).toHaveTextContent("Downloading 1.21.72.01.");

    send({ event: "progress", file: "base.apk", done: 0, total: 200_000_000 });
    send({ event: "progress", file: "base.apk", done: 50_000_000, total: 200_000_000 });
    send({ event: "progress", file: "split.apk", done: 0, total: 10_000_000 });

    const base = screen.getByRole("progressbar", { name: "base.apk" });
    expect(base).toHaveAttribute("aria-valuenow", "25");
    expect(base).toHaveAttribute("aria-valuemin", "0");
    expect(base).toHaveAttribute("aria-valuemax", "100");
    expect(base).toHaveAttribute("aria-valuetext", "50 MB of 200 MB");
    expect(screen.getByRole("progressbar", { name: "split.apk" })).toHaveAttribute("aria-valuenow", "0");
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

    const bars = screen.getAllByRole("progressbar");
    expect(bars.map((bar) => bar.getAttribute("aria-label"))).toEqual(["base.apk", "Other files"]);
    const other = screen.getByRole("progressbar", { name: "Other files" });
    expect(other).toHaveAttribute("aria-valuenow", "70");
    expect(other).toHaveAttribute("aria-valuetext", "35 MB of 50 MB");
    expect(screen.getByText("Other files")).toBeInTheDocument();
    for (const id of ["playfab", "graphics", "mod", "libmaesdk"]) {
      expect(screen.queryByText(id)).toBeNull();
    }
  });

  it("gives a launch-file source the panel doesn't know its own row", async () => {
    backend();
    await startDownload();

    send({ event: "progress", file: "playfab", done: 1_000_000, total: 2_000_000 });
    send({ event: "progress", file: "shaders", done: 3_000_000, total: 4_000_000 });

    expect(screen.getByRole("progressbar", { name: "Other files" })).toHaveAttribute("aria-valuenow", "50");
    expect(screen.getByRole("progressbar", { name: "shaders" })).toHaveAttribute("aria-valuenow", "75");
  });

  it("runs one download at a time: the other buttons are off while it runs", async () => {
    backend();
    await startDownload();

    expect(downloadButton("1.21.70.03")).toBeDisabled();
    expect(downloadButton("1.21.70.03")).toHaveAccessibleDescription(
      "1.21.72.01 is downloading. One version downloads at a time.",
    );
    await userEvent.click(downloadButton("1.21.70.03"));
    expect(calls("versions_download")).toHaveLength(1);
  });

  it("shows unpacking without a Cancel button, since an unpacking download always finishes", async () => {
    backend();
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 200, total: 200 });
    send({ event: "extracting" });

    const unpacking = screen.getByRole("progressbar", { name: "Unpacking the game files" });
    expect(unpacking).not.toHaveAttribute("aria-valuenow");
    expect(screen.queryByRole("button", { name: /Cancel/ })).toBeNull();
  });

  it("ends with the version folder and copies its path", async () => {
    backend();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    await startDownload();
    send({ event: "extracting" });
    send({ event: "finished", path: "/data/bmac/versions/1.21.72.01", apks_left: 0 });

    expect(within(row("1.21.72.01")).getByText("/data/bmac/versions/1.21.72.01")).toBeInTheDocument();
    expect(announcer()).toHaveTextContent("1.21.72.01 is downloaded.");
    expect(screen.queryByText(/could not be deleted/)).toBeNull();
    expect(downloadButton("1.21.70.03")).toBeEnabled();

    // The clipboard is written in the click itself, while the page still has the user's gesture.
    fireEvent.click(within(row("1.21.72.01")).getByRole("button", { name: "Copy path" }));
    expect(writeText).toHaveBeenCalledWith("/data/bmac/versions/1.21.72.01");

    await vi.waitFor(() => expect(announcer()).toHaveTextContent("Path copied."));
  });

  it("says where APK files that could not be deleted are", async () => {
    backend();
    await startDownload();
    send({ event: "finished", path: "/data/bmac/versions/1.21.72.01", apks_left: 2 });

    expect(within(row("1.21.72.01")).getByText(/2 downloaded APK files could not be deleted/)).toHaveTextContent(
      "/data/bmac/downloads/1.21.72.01",
    );
  });

  it("says so when the path cannot be copied", async () => {
    backend();
    const writeText = vi.fn().mockRejectedValue(new Error("not allowed"));
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    await startDownload();
    send({ event: "finished", path: "/data/bmac/versions/1.21.72.01", apks_left: 0 });

    await userEvent.click(within(row("1.21.72.01")).getByRole("button", { name: "Copy path" }));

    expect(announcer()).toHaveTextContent("Couldn't copy the path. Select it and copy it by hand.");
  });

  it("cancels the running download by name", async () => {
    backend();
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 10, total: 200 });
    expect(within(row("1.21.72.01")).getByRole("button", { name: "Cancel download" })).toHaveFocus();

    await userEvent.click(within(row("1.21.72.01")).getByRole("button", { name: "Cancel download" }));

    expect(calls("versions_download_cancel")).toEqual([["versions_download_cancel", { name: "1.21.72.01" }]]);
    expect(within(row("1.21.72.01")).getByRole("button", { name: /Cancelling/ })).toBeDisabled();

    send({ event: "cancelled" });

    expect(announcer()).toHaveTextContent("The download of 1.21.72.01 was cancelled.");
    expect(within(row("1.21.72.01")).getByText("Download cancelled")).toBeInTheDocument();
    expect(downloadButton("1.21.72.01")).toBeEnabled();
    expect(downloadButton("1.21.72.01")).toHaveFocus();
  });

  const failures: [string, string][] = [
    ["no_space", "Not enough disk space"],
    ["network", "Couldn't reach Google Play"],
    ["check_failed", "A downloaded file didn't check out"],
    ["not_signed_in", "Not signed in to Google Play"],
    ["not_checked_in", "Google Play isn't set up yet"],
    ["unknown_version", "This version isn't in the list any more"],
    ["not_offered", "Google Play doesn't offer this version"],
    ["busy", "Another download is running"],
    ["disk", "Couldn't check the disk"],
    ["folder_unwritable", "Couldn't save the files"],
    ["unusable", "Google Play sent something bmac can't use"],
    ["internal", "The download stopped unexpectedly"],
    ["unknown", "The download didn't finish"],
  ];

  it.each(failures)("explains a %s failure in plain words and retries", async (kind, title) => {
    backend();
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 10, total: 200 });
    send({ event: "failed", kind });

    expect(within(row("1.21.72.01")).getByText(title)).toBeInTheDocument();
    expect(announcer()).toHaveTextContent(`1.21.72.01 didn't download. ${title}.`);
    expect(screen.queryByRole("progressbar")).toBeNull();
    // Only a cancel keeps the downloaded part: a failed unpacking deletes the downloads folder.
    expect(row("1.21.72.01")).not.toHaveTextContent(/kept/);

    await userEvent.click(within(row("1.21.72.01")).getByRole("button", { name: "Retry download" }));

    expect(calls("versions_download")).toHaveLength(2);
    expect(calls("versions_download")[1]![1]).toMatchObject({ name: "1.21.72.01" });
  });

  it("explains a download the backend refuses at once as busy", async () => {
    backend({ download: () => Promise.reject("busy") });
    await ready();
    await userEvent.click(downloadButton("1.21.72.01"));

    expect(await within(row("1.21.72.01")).findByText("Another download is running")).toBeInTheDocument();
    expect(downloadButton("1.21.70.03")).toBeEnabled();
  });

  it.each(["terms_not_accepted", "terms_changed"])(
    "reads Google Play's terms again after a %s failure, and never accepts them",
    async (kind) => {
      let setups = 0;
      backend({
        setup: async () => {
          setups += 1;
          return setups === 1 ? { state: "not_required" } : { state: "required", content: "<p>New terms</p>" };
        },
      });
      await startDownload();
      send({ event: "failed", kind });

      expect(
        within(row("1.21.72.01")).getByText(
          "Review and accept Google Play's terms, then download again.",
        ),
      ).toBeInTheDocument();
      expect(await screen.findByRole("dialog")).toBeInTheDocument();
      expect(calls("google_setup")).toHaveLength(2);
      expect(calls("google_accept_terms")).toHaveLength(0);
    },
  );

  it("shows no panel and says nothing when a download is refused as already installed", async () => {
    backend();
    await startDownload();
    send({ event: "failed", kind: "already_installed" });

    await vi.waitFor(() => expect(calls("versions_installed").length).toBeGreaterThan(1));
    // The installed list here never holds the version, so its answer must not bring a panel back.
    await act(async () => {});
    expect(announcer()).toHaveTextContent(/^$/);
    expect(within(row("1.21.72.01")).queryByRole("button", { name: "Retry download" })).toBeNull();
    expect(within(row("1.21.72.01")).queryByText(/can't be used|already downloaded/)).toBeNull();
  });

  it("ends as an internal failure when the backend returns without a last event", async () => {
    const { download, end } = resolvable();
    backend({ download });
    await startDownload();
    send({ event: "progress", file: "base.apk", done: 10, total: 200 });

    vi.useFakeTimers();
    await end();
    expect(screen.getByRole("progressbar", { name: "base.apk" })).toBeInTheDocument();
    act(() => vi.advanceTimersByTime(5_000));

    expect(within(row("1.21.72.01")).getByText("The download stopped unexpectedly")).toBeInTheDocument();
  });

  it("lets a last event that arrives after the backend returned replace the internal failure", async () => {
    const { download, end } = resolvable();
    backend({ download });
    await startDownload();

    vi.useFakeTimers();
    await end();
    act(() => vi.advanceTimersByTime(5_000));
    send({ event: "finished", path: "/data/bmac/versions/1.21.72.01", apks_left: 0 });

    expect(within(row("1.21.72.01")).getByText("/data/bmac/versions/1.21.72.01")).toBeInTheDocument();
    expect(within(row("1.21.72.01")).queryByText("The download stopped unexpectedly")).toBeNull();
  });

  it("keeps a last event that arrives just after the backend returned", async () => {
    const { download, end } = resolvable();
    backend({ download });
    await startDownload();

    vi.useFakeTimers();
    await end();
    send({ event: "cancelled" });
    act(() => vi.advanceTimersByTime(5_000));

    expect(within(row("1.21.72.01")).getByText("Download cancelled")).toBeInTheDocument();
  });

  it("cancels a running download when the screen goes away", async () => {
    backend();
    const { unmount } = await startDownload();

    unmount();

    expect(calls("versions_download_cancel")).toEqual([["versions_download_cancel", { name: "1.21.72.01" }]]);
  });

  it("keeps Download off while Google Play is being checked", async () => {
    backend({ setup: () => new Promise(() => {}) });
    renderLibrary();

    await vi.waitFor(() =>
      expect(downloadButton("1.21.72.01")).toHaveAccessibleDescription("Checking Google Play…"),
    );
    expect(downloadButton("1.21.72.01")).toBeDisabled();
  });

  it("starts one download for a fast double click", async () => {
    backend();
    await ready();
    const button = downloadButton("1.21.72.01");

    // Both clicks land before React re-renders, as a quick double click can.
    act(() => {
      button.click();
      button.click();
    });

    expect(calls("versions_download")).toHaveLength(1);
  });

  it("drops the per-row entrance delay under reduced motion", () => {
    expect(rowDelay(4, false)).toBeGreaterThan(0);
    expect(rowDelay(4, true)).toBe(0);
  });
});
