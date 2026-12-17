import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { GetTheGame } from "../versions/GetTheGame";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

type Command = "google_status" | "google_sign_in" | "google_sign_out" | "google_setup" | "google_accept_terms";
type Answer = (args?: { shown: string }) => Promise<unknown>;

function backend(commands: Partial<Record<Command, Answer>>) {
  invoke.mockImplementation((command: string, args?: { shown: string }) => {
    if (command === "versions_remote") return Promise.resolve([]);
    const answer = commands[command as Command];
    if (!answer) throw new Error(`unexpected command ${command}`);
    return answer(args);
  });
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

describe("Google Play terms screen", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("shows Google's request and text after sign-in, with no checkbox or marketing option", async () => {
    backend({ google_status: signedIn, google_setup: required(terms) });
    render(<GetTheGame />);

    const dialog = await termsDialog();
    expect(dialog).toHaveTextContent(
      "Google asks you to accept the Google Play Terms of Service before you can download.",
    );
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
    render(<GetTheGame />);

    const dialog = await termsDialog();
    const text = within(dialog).getByRole("region", { name: "Terms from Google" });
    await vi.waitFor(() => expect(text).toHaveFocus());
    await userEvent.keyboard("{Enter}");

    expect(accepts()).toHaveLength(0);
  });

  it("accepts exactly once, with Google's raw content, on a click on Accept", async () => {
    backend({ google_status: signedIn, google_setup: required(terms), google_accept_terms: async () => "accepted" });
    render(<GetTheGame />);

    await userEvent.click(within(await termsDialog()).getByRole("button", { name: "Accept" }));

    expect(await screen.findByText("Google Play's terms accepted")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(accepts()).toEqual([["google_accept_terms", { shown: terms }]]);
    expect(screen.getByRole("status")).toHaveTextContent("You accepted Google Play's terms");
  });

  it("calls nothing on Not now, and lets the user review the terms again", async () => {
    backend({ google_status: signedIn, google_setup: required(terms) });
    render(<GetTheGame />);

    await userEvent.click(within(await termsDialog()).getByRole("button", { name: "Not now" }));

    expect(screen.queryByRole("dialog")).toBeNull();
    const review = screen.getByRole("button", { name: "Review terms" });
    await vi.waitFor(() => expect(review).toHaveFocus());
    expect(screen.getByText("Downloads stay off until you accept them.")).toBeInTheDocument();
    await userEvent.click(review);
    expect(await termsDialog()).toBeInTheDocument();
    expect(accepts()).toHaveLength(0);
  });

  it("calls nothing on Escape or the close button", async () => {
    backend({ google_status: signedIn, google_setup: required(terms) });
    render(<GetTheGame />);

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
    const { unmount } = render(<GetTheGame />);

    await termsDialog();
    unmount();

    expect(accepts()).toHaveLength(0);
  });

  it("skips the terms screen when Google asks for none", async () => {
    backend({ google_status: signedIn, google_setup: async () => ({ state: "not_required" }) });
    render(<GetTheGame />);

    expect(await screen.findByText("Google Play is ready")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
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
    render(<GetTheGame />);

    await userEvent.click(within(await termsDialog()).getByRole("button", { name: "Accept" }));

    const dialog = await termsDialog();
    expect(await within(dialog).findByRole("alert", { name: "Google changed its terms" })).toBeInTheDocument();
    expect(within(dialog).getByRole("region", { name: "Terms from Google" })).toHaveTextContent("New terms");
    expect(dialog).not.toHaveTextContent("Old terms");
    expect(accepts()).toHaveLength(1);

    await userEvent.click(within(dialog).getByRole("button", { name: "Accept" }));

    expect(await screen.findByText("Google Play's terms accepted")).toBeInTheDocument();
    expect(accepts().map(([, args]) => args)).toEqual([{ shown: "Old terms" }, { shown: "New terms" }]);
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
    render(<GetTheGame />);

    const dialog = await termsDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Accept" }));

    expect(await within(dialog).findByRole("alert", { name: "Couldn't accept the terms" })).toHaveTextContent(
      "Check your internet connection",
    );
    expect(accepts()).toHaveLength(1);
    await userEvent.click(within(dialog).getByRole("button", { name: "Accept" }));
    expect(await screen.findByText("Google Play's terms accepted")).toBeInTheDocument();
    expect(accepts()).toHaveLength(2);
  });

  it("renders hostile terms as text only: no code text and no element from them", async () => {
    const hostile = [
      '<p>Terms <script>stolen()</script><style>body { display: none }</style><svg onload="stolen()"></svg>apply</p>',
      '<p>More <img src="https://tracker.example/pixel.png" onerror="stolen()"></p>',
      '<p><a href="javascript:stolen()">Read more</a></p>',
    ].join("");
    backend({ google_status: signedIn, google_setup: required(hostile) });
    render(<GetTheGame />);

    const dialog = await termsDialog();
    const text = within(dialog).getByRole("region", { name: "Terms from Google" });

    expect(within(text).getAllByRole("paragraph").map((p) => p.textContent)).toEqual([
      "Terms apply",
      "More",
      "Read more",
    ]);
    expect(text).not.toHaveTextContent(/stolen|display/);
    expect(dialog.querySelector("script, style, svg, img, link, a, [onload], [onerror]")).toBeNull();
    expect(document.body.querySelector("script, svg, img, a, [onload], [onerror]")).toBeNull();
  });

  it("shows every word of terms without HTML markup, exactly as sent", async () => {
    backend({ google_status: signedIn, google_setup: required("Terms <v2> apply\nto you & me") });
    render(<GetTheGame />);

    const text = within(await termsDialog()).getByRole("region", { name: "Terms from Google" });

    expect(within(text).getByRole("paragraph").textContent).toBe("Terms <v2> apply\nto you & me");
  });

  it("refuses to accept terms it cannot show", async () => {
    backend({
      google_status: signedIn,
      google_setup: required("<p> </p><script>stolen()</script>"),
      google_accept_terms: async () => "accepted",
    });
    render(<GetTheGame />);

    const dialog = await termsDialog();
    expect(dialog).toHaveTextContent("bmac couldn't show Google's terms, so they can't be accepted here.");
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
    render(<GetTheGame />);

    await userEvent.click(await screen.findByRole("button", { name: "Sign in with Google" }));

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
    render(<GetTheGame />);

    const alert = await screen.findByRole("alert", { name: "Couldn't set up Google Play" });
    await userEvent.click(within(alert).getByRole("button", { name: "Retry" }));

    expect(await termsDialog()).toBeInTheDocument();
    expect(accepts()).toHaveLength(0);
  });
});
