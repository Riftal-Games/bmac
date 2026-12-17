import { beforeEach, describe, expect, it, vi } from "vitest";
import { googleSignIn, googleSignOut, googleStatus } from "./google";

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
