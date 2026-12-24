import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Library } from "../library/Library";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

type Command = "google_status" | "google_sign_in" | "google_sign_out" | "google_setup" | "google_accept_terms";
type Answer = (args?: { shown: string }) => Promise<unknown>;

function backend(commands: Partial<Record<Command, Answer>>) {
  invoke.mockImplementation((command: string, args?: { shown: string }) => {
    if (command === "versions_remote") {
      return Promise.resolve([{ name: "1.21.72.01", code: 1, beta: false, runs_on_this_mac: true }]);
    }
    if (command === "app_version") return Promise.resolve("1.2.3");
    if (command === "profiles_list") return Promise.resolve([{ id: "p1", name: "Survival", version: "1.21.72.01" }]);
    if (command === "versions_installed") return Promise.resolve([]);
    if (command === "content_worlds") return Promise.resolve([]);
    if (command === "content_packs") return Promise.resolve([]);
    const answer = commands[command as Command];
    if (!answer) throw new Error(`unexpected command ${command}`);
    return answer(args);
  });
}

// The frame opens on the first profile, whose version isn't downloaded, so its header offers Download.
function renderLibrary() {
  return render(<Library />);
}

const signedIn = async () => ({ state: "signed_in", email: "player@example.com" });
const terms = "<p>Google Play Terms of Service</p><p>You agree to these terms.</p>";
const required = (content: string) => async () => ({
  state: "required",
  content,
  marketing_checkbox_text: "Send me Google Play offers",
});

function accepts() {
  return invoke.mock.calls.filter(([name]) => name === "google_accept_terms");
}

async function termsDialog() {
  return screen.findByRole("dialog", { name: "Accept Google Play's terms" });
}

const download = () => within(screen.getByTestId("profile-pane")).findByRole("button", { name: "Download" });

// Accepting is done once the dialog closes and downloads may start; the frame shows no row for it.
async function acceptedAndReady() {
  await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await vi.waitFor(async () => expect(await download()).not.toHaveAttribute("aria-disabled"));
  expect(within(screen.getByTestId("account-slot")).getByRole("status")).toHaveTextContent(
    "Google Play's terms accepted",
  );
}

describe("Google Play terms screen", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("shows Google's request and text after sign-in, with no checkbox or marketing option", async () => {
    backend({ google_status: signedIn, google_setup: required(terms) });
    renderLibrary();

    const dialog = await termsDialog();
    expect(dialog).toHaveAccessibleDescription("Read them, then accept.");
    const text = within(dialog).getByRole("region", { name: "Terms from Google" });
    expect(within(text).getAllByRole("paragraph").map((p) => p.textContent)).toEqual([
      "Google Play Terms of Service",
      "You agree to these terms.",
    ]);
    expect(within(dialog).getByRole("button", { name: "Accept" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Not now" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("checkbox")).toBeNull();
    expect(document.querySelector("input, select, textarea")).toBeNull();
    expect(document.body).not.toHaveTextContent("Send me Google Play offers");
    expect(accepts()).toHaveLength(0);
  });

  it("starts focus on the terms text, so Enter alone accepts nothing", async () => {
    backend({ google_status: signedIn, google_setup: required(terms) });
    renderLibrary();

    const dialog = await termsDialog();
    const text = within(dialog).getByRole("region", { name: "Terms from Google" });
    await vi.waitFor(() => expect(text).toHaveFocus());
    await userEvent.keyboard("{Enter}");

    expect(accepts()).toHaveLength(0);
  });

  it("accepts exactly once, with Google's raw content, on a click on Accept", async () => {
    backend({ google_status: signedIn, google_setup: required(terms), google_accept_terms: async () => "accepted" });
    renderLibrary();

    await userEvent.click(within(await termsDialog()).getByRole("button", { name: "Accept" }));

    await acceptedAndReady();
    expect(accepts()).toEqual([["google_accept_terms", { shown: terms }]]);
  });

  it("calls nothing on Not now, and lets the user review the terms again", async () => {
    backend({ google_status: signedIn, google_setup: required(terms) });
    renderLibrary();

    await userEvent.click(within(await termsDialog()).getByRole("button", { name: "Not now" }));

    expect(screen.queryByRole("dialog")).toBeNull();
    const review = screen.getByRole("button", { name: "Review terms" });
    await vi.waitFor(() => expect(review).toHaveFocus());
    expect(screen.getByText("Accept Google Play's terms to download")).toBeInTheDocument();
    expect(await download()).toHaveAttribute("aria-disabled", "true");
    expect(await download()).toHaveAccessibleDescription("Accept Google Play's terms to download");
    await userEvent.click(review);
    expect(await termsDialog()).toBeInTheDocument();
    expect(accepts()).toHaveLength(0);
  });

  it("opens by itself while Settings is showing, and on Not now accepts nothing and focuses Settings", async () => {
    let answer: (value: unknown) => void = () => {};
    backend({ google_status: signedIn, google_setup: () => new Promise((resolve) => (answer = resolve)) });
    renderLibrary();
    const nav = screen.getByRole("navigation", { name: "Library" });
    await userEvent.click(within(nav).getByRole("button", { name: "Settings" }));

    await act(async () => answer({ state: "required", content: terms }));
    await userEvent.click(within(await termsDialog()).getByRole("button", { name: "Not now" }));

    expect(screen.queryByRole("dialog")).toBeNull();
    // Review terms sits in the profile header, which Settings replaces, so focus goes to the place that is showing.
    await vi.waitFor(() => expect(within(nav).getByRole("button", { name: "Settings" })).toHaveFocus());
    expect(accepts()).toHaveLength(0);
  });

  it("calls nothing on Escape or the close button", async () => {
    backend({ google_status: signedIn, google_setup: required(terms) });
    renderLibrary();

    await termsDialog();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Review terms" }));
    await userEvent.click(within(await termsDialog()).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).toBeNull();

    expect(accepts()).toHaveLength(0);
  });

  it("calls nothing when the screen goes away with the terms open", async () => {
    backend({ google_status: signedIn, google_setup: required(terms) });
    const { unmount } = renderLibrary();

    await termsDialog();
    unmount();

    expect(accepts()).toHaveLength(0);
  });

  it("skips the terms screen when Google asks for none", async () => {
    backend({ google_status: signedIn, google_setup: async () => ({ state: "not_required" }) });
    renderLibrary();

    await vi.waitFor(async () => expect(await download()).not.toHaveAttribute("aria-disabled"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByRole("button", { name: "Review terms" })).toBeNull();
    expect(accepts()).toHaveLength(0);
  });

  it("shows changed terms and asks for a new click instead of accepting them", async () => {
    let setups = 0;
    backend({
      google_status: signedIn,
      google_setup: async () => {
        setups += 1;
        return { state: "required", content: setups === 1 ? "Old terms" : "New terms" };
      },
      google_accept_terms: async (args) => (args?.shown === "New terms" ? "accepted" : Promise.reject("terms_changed")),
    });
    renderLibrary();

    await userEvent.click(within(await termsDialog()).getByRole("button", { name: "Accept" }));

    const dialog = await termsDialog();
    expect(await within(dialog).findByRole("alert", { name: "Google changed its terms" })).toBeInTheDocument();
    expect(within(dialog).getByRole("region", { name: "Terms from Google" })).toHaveTextContent("New terms");
    expect(dialog).not.toHaveTextContent("Old terms");
    expect(accepts()).toHaveLength(1);

    await userEvent.click(within(dialog).getByRole("button", { name: "Accept" }));

    await acceptedAndReady();
    expect(accepts().map(([, args]) => args)).toEqual([{ shown: "Old terms" }, { shown: "New terms" }]);
  });

  it("drops the changed-terms warning once accepting the new ones has failed", async () => {
    let setups = 0;
    backend({
      google_status: signedIn,
      google_setup: async () => {
        setups += 1;
        return { state: "required", content: setups === 1 ? "Old terms" : "New terms" };
      },
      google_accept_terms: async (args) => Promise.reject(args?.shown === "New terms" ? "refused" : "terms_changed"),
    });
    renderLibrary();
    await userEvent.click(within(await termsDialog()).getByRole("button", { name: "Accept" }));
    const dialog = await termsDialog();
    await within(dialog).findByRole("alert", { name: "Google changed its terms" });

    await userEvent.click(within(dialog).getByRole("button", { name: "Accept" }));

    await within(dialog).findByRole("alert", { name: "Couldn't accept the terms" });
    expect(within(dialog).queryByRole("alert", { name: "Google changed its terms" })).toBeNull();
  });

  it("shows the progress cursor, not the refusing one, while accepting", async () => {
    backend({ google_status: signedIn, google_setup: required(terms), google_accept_terms: () => new Promise(() => {}) });
    renderLibrary();
    const accept = within(await termsDialog()).getByRole("button", { name: "Accept" });

    await userEvent.click(accept);

    expect(accept).toHaveClass("cursor-progress");
    expect(accept).not.toHaveClass("aria-disabled:cursor-not-allowed");
  });

  it("reports a failed accept and accepts again only on another click", async () => {
    let attempts = 0;
    backend({
      google_status: signedIn,
      google_setup: required(terms),
      google_accept_terms: async () => {
        attempts += 1;
        if (attempts === 1) throw "network";
        return "accepted";
      },
    });
    renderLibrary();

    const dialog = await termsDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Accept" }));

    expect(await within(dialog).findByRole("alert", { name: "Couldn't accept the terms" })).toHaveTextContent(
      "Check your internet connection",
    );
    expect(accepts()).toHaveLength(1);
    await userEvent.click(within(dialog).getByRole("button", { name: "Accept" }));
    await acceptedAndReady();
    expect(accepts()).toHaveLength(2);
  });

  it("renders hostile terms as text only: no code text and no element from them", async () => {
    const hostile = [
      '<p>Terms <script>stolen()</script><style>body { display: none }</style><svg onload="stolen()"></svg>apply</p>',
      '<p>More <img src="https://tracker.example/pixel.png" onerror="stolen()"></p>',
      '<p><a href="javascript:stolen()">Read more</a></p>',
    ].join("");
    backend({ google_status: signedIn, google_setup: required(hostile) });
    renderLibrary();

    const dialog = await termsDialog();
    const text = within(dialog).getByRole("region", { name: "Terms from Google" });

    expect(within(text).getAllByRole("paragraph").map((p) => p.textContent)).toEqual([
      "Terms apply",
      "More",
      "Read more",
    ]);
    expect(text).not.toHaveTextContent(/stolen|display/);
    expect(dialog.querySelector("script, style, svg, img, link, a, [onload], [onerror]")).toBeNull();
    expect(document.body.querySelector("script, img, a, [onload], [onerror]")).toBeNull();
    // The frame's own line icons are the only drawings on the page.
    for (const svg of document.body.querySelectorAll("svg")) {
      expect(svg.closest("[role=dialog]")).toBeNull();
      expect(svg).toHaveAttribute("aria-hidden", "true");
    }
  });

  it("shows every word of terms without HTML markup, exactly as sent", async () => {
    backend({ google_status: signedIn, google_setup: required("Terms <v2> apply\nto you & me") });
    renderLibrary();

    const text = within(await termsDialog()).getByRole("region", { name: "Terms from Google" });

    expect(within(text).getByRole("paragraph").textContent).toBe("Terms <v2> apply\nto you & me");
  });

  it("refuses to accept terms it cannot show", async () => {
    backend({
      google_status: signedIn,
      google_setup: required("<p> </p><script>stolen()</script>"),
      google_accept_terms: async () => "accepted",
    });
    renderLibrary();

    const dialog = await termsDialog();
    expect(dialog).toHaveTextContent("Couldn't show Google's terms, so they can't be accepted.");
    const accept = within(dialog).getByRole("button", { name: "Accept" });
    expect(accept).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(accept);

    expect(accepts()).toHaveLength(0);
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("asks again after a new sign-in, and never accepts on that path", async () => {
    backend({
      google_status: async () => ({ state: "signed_out" }),
      google_sign_in: signedIn,
      google_setup: required(terms),
    });
    renderLibrary();

    await userEvent.click(await screen.findByRole("button", { name: "Sign in" }));

    expect(await termsDialog()).toBeInTheDocument();
    expect(accepts()).toHaveLength(0);
  });

  it("reports a failed Play setup and retries it without accepting anything", async () => {
    let setups = 0;
    backend({
      google_status: signedIn,
      google_setup: async () => {
        setups += 1;
        if (setups === 1) throw "network";
        return { state: "required", content: terms };
      },
    });
    renderLibrary();

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Couldn't set up Google Play. Check your internet connection, then try again.");
    expect(await download()).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(within(alert).getByRole("button", { name: "Retry" }));

    expect(await termsDialog()).toBeInTheDocument();
    expect(accepts()).toHaveLength(0);
  });
});
