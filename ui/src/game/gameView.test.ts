import { describe, expect, it } from "vitest";
import { gameView, playingProfile, type GameCheck, type GameSession } from "./gameView";

const idle: GameSession = { status: "idle" };
const ready: GameCheck = { status: "ready", profileId: "p1", state: { state: "ready" } };

describe("gameView", () => {
  it("is ready when the profile's check is ready and no game runs", () => {
    expect(gameView("p1", idle, ready)).toEqual({ status: "ready" });
  });

  it("waits while the check runs, or while the answer is another profile's", () => {
    expect(gameView("p1", idle, { status: "loading", profileId: "p1" })).toEqual({ status: "checking" });
    expect(gameView("p2", idle, ready)).toEqual({ status: "checking" });
  });

  it("leaves the decision to the launch when the check fails", () => {
    expect(gameView("p1", idle, { status: "error", profileId: "p1", kind: "disk" })).toEqual({ status: "ready" });
  });

  it("gives each refusal its reason", () => {
    const refused = (state: "no_recipe" | "engine_missing" | "files_wrong"): GameCheck => ({
      status: "ready",
      profileId: "p1",
      state: { state },
    });
    expect(gameView("p1", idle, refused("no_recipe"))).toEqual({
      status: "blocked",
      reason: "This version can't be played yet",
    });
    expect(gameView("p1", idle, refused("engine_missing"))).toEqual({
      status: "blocked",
      reason: "Playing isn't available yet",
    });
    expect(gameView("p1", idle, refused("files_wrong"))).toEqual({
      status: "blocked",
      reason: "Playing isn't available yet",
    });
  });

  it("follows this profile's session before its check", () => {
    expect(gameView("p1", { status: "starting", profileId: "p1" }, ready)).toEqual({ status: "starting" });
    expect(gameView("p1", { status: "playing", profileId: "p1", attached: true }, ready)).toEqual({
      status: "playing",
    });
    expect(gameView("p1", { status: "stopping", profileId: "p1", attached: false }, ready)).toEqual({
      status: "stopping",
    });
  });

  it("says Minecraft is already running while another profile's game starts or runs", () => {
    const running = { status: "blocked", reason: "Minecraft is already running" };
    expect(gameView("p1", { status: "starting", profileId: "p2" }, ready)).toEqual(running);
    expect(gameView("p1", { status: "playing", profileId: "p2", attached: false }, ready)).toEqual(running);
    const answer: GameCheck = { status: "ready", profileId: "p1", state: { state: "playing", profileId: "p2" } };
    expect(gameView("p1", idle, answer)).toEqual(running);
  });

  it("waits for the next check when an old answer names this profile's game and no session holds it", () => {
    const answer: GameCheck = { status: "ready", profileId: "p1", state: { state: "playing", profileId: "p1" } };
    expect(gameView("p1", idle, answer)).toEqual({ status: "checking" });
  });
});

describe("playingProfile", () => {
  it("names the profile whose game runs, stopping included, and nothing before it starts", () => {
    expect(playingProfile(idle)).toBeNull();
    expect(playingProfile({ status: "starting", profileId: "p1" })).toBeNull();
    expect(playingProfile({ status: "playing", profileId: "p1", attached: true })).toBe("p1");
    expect(playingProfile({ status: "stopping", profileId: "p2", attached: false })).toBe("p2");
  });
});
