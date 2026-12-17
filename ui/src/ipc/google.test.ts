import { beforeEach, describe, expect, it, vi } from "vitest";
import { googleAcceptTerms, googleSetup, googleSignIn, googleSignOut, googleStatus } from "./google";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

describe("google IPC wrappers", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("keeps only the state and e-mail from the backend's answer", async () => {
    invoke.mockResolvedValue({ state: "signed_in", email: "player@example.com", token: "oauth2_4/secret" });

    const account = await googleStatus();

    expect(account).toEqual({ state: "signed_in", email: "player@example.com" });
    expect(JSON.stringify(account)).not.toContain("secret");
    expect(invoke).toHaveBeenCalledWith("google_status");
  });

  it("reads a signed-in answer without an e-mail as a null e-mail", async () => {
    invoke.mockResolvedValue({ state: "signed_in" });
    await expect(googleSignIn()).resolves.toEqual({ state: "signed_in", email: null });
    expect(invoke).toHaveBeenCalledWith("google_sign_in");
  });

  it("rejects with the backend's error kind", async () => {
    invoke.mockRejectedValue("timed_out");
    await expect(googleSignIn()).rejects.toBe("timed_out");
  });

  it("rejects with unknown for an error outside the contract, without passing its text on", async () => {
    invoke.mockRejectedValue("command google_sign_out not found");
    await expect(googleSignOut()).rejects.toBe("unknown");
  });

  it("rejects with unknown when the answer has no known state", async () => {
    invoke.mockResolvedValue({ state: "maybe" });
    await expect(googleStatus()).rejects.toBe("unknown");
  });
});

describe("google Play terms wrappers", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("reads required terms as their raw content and drops the marketing checkbox text", async () => {
    invoke.mockResolvedValue({ state: "required", content: "<p>Terms</p>", marketing_checkbox_text: "Send me offers" });

    const terms = await googleSetup();

    expect(terms).toEqual({ state: "required", content: "<p>Terms</p>" });
    expect(JSON.stringify(terms)).not.toContain("offers");
    expect(invoke).toHaveBeenCalledWith("google_setup");
  });

  it("reads terms that are not required", async () => {
    invoke.mockResolvedValue({ state: "not_required" });
    await expect(googleSetup()).resolves.toEqual({ state: "not_required" });
  });

  it("rejects with unknown when required terms carry no content", async () => {
    invoke.mockResolvedValue({ state: "required", content: 7 });
    await expect(googleSetup()).rejects.toBe("unknown");
  });

  it("passes the shown content through unchanged when accepting", async () => {
    invoke.mockResolvedValue("accepted");
    const shown = "  <p>Terms &amp; conditions</p>\n";

    await expect(googleAcceptTerms(shown)).resolves.toBe("accepted");

    expect(invoke).toHaveBeenCalledWith("google_accept_terms", { shown });
  });

  it("reads nothing_to_accept", async () => {
    invoke.mockResolvedValue("nothing_to_accept");
    await expect(googleAcceptTerms("x")).resolves.toBe("nothing_to_accept");
  });

  it("rejects with terms_changed when Google's terms are no longer the shown ones", async () => {
    invoke.mockRejectedValue("terms_changed");
    await expect(googleAcceptTerms("x")).rejects.toBe("terms_changed");
  });

  it("rejects with unknown for an answer or error outside the contract", async () => {
    invoke.mockResolvedValue("probably");
    await expect(googleAcceptTerms("x")).rejects.toBe("unknown");
    invoke.mockRejectedValue("Google said: 500 Internal Server Error");
    await expect(googleSetup()).rejects.toBe("unknown");
  });
});
