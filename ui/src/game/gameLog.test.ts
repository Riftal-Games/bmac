import { describe, expect, it, vi } from "vitest";
import { GameLog, MAX_LOG_LINES, type LogChunk } from "./gameLog";

const lines = (from: number, count: number) => Array.from({ length: count }, (_, i) => `line ${from + i}`);
const all = (log: GameLog) => log.snapshot().chunks.flatMap(({ lines }) => lines);

describe("GameLog", () => {
  it("has no owner and no lines until a game begins", () => {
    const log = new GameLog();

    expect(log.owner()).toBeNull();
    expect(log.snapshot().count).toBe(0);
  });

  it("keeps one chunk per batch, in order, for the game's profile", () => {
    const log = new GameLog();

    log.begin("p1", 1);
    log.append(["a", "b"]);
    log.append(["c"]);

    expect(log.owner()).toBe("p1");
    expect(log.snapshot().chunks.map(({ lines }) => lines)).toEqual([["a", "b"], ["c"]]);
    expect(log.snapshot().count).toBe(3);
  });

  it("begins once per run, so a later event of the same run keeps the lines", () => {
    const log = new GameLog();
    log.begin("p1", 1);
    log.append(["a"]);

    log.begin("p1", 1);

    expect(all(log)).toEqual(["a"]);
  });

  it("keeps only the newest lines, dropping whole chunks first", () => {
    const log = new GameLog();
    log.begin("p1", 1);
    log.append(lines(0, 100));
    log.append(lines(100, MAX_LOG_LINES - 50));
    const [first, second] = log.snapshot().chunks as [LogChunk, LogChunk];
    expect(first.lines[0]).toBe("line 50");

    log.append(lines(MAX_LOG_LINES + 50, 120));

    const shown = all(log);
    expect(shown).toHaveLength(MAX_LOG_LINES);
    expect(log.snapshot().count).toBe(MAX_LOG_LINES);
    expect(shown[0]).toBe("line 170");
    expect(shown.at(-1)).toBe(`line ${MAX_LOG_LINES + 169}`);
    expect(log.snapshot().chunks.map(({ id }) => id)).not.toContain(first.id);
    // The chunk cut at the front keeps its id, so its view is updated rather than replaced.
    expect(log.snapshot().chunks[0]?.id).toBe(second.id);
  });

  it("tells subscribers of each change, and ignores an empty batch", () => {
    const log = new GameLog();
    const listener = vi.fn();
    const unsubscribe = log.subscribe(listener);

    log.begin("p1", 1);
    log.append([]);
    log.append(["a"]);
    unsubscribe();
    log.append(["b"]);

    expect(listener).toHaveBeenCalledTimes(2);
  });

  it("forgets the lines and the owner when cleared, and ignores lines until the next game begins", () => {
    const log = new GameLog();
    log.begin("p1", 1);
    log.append(["a"]);

    log.clear();
    log.append(["stray"]);

    expect(log.owner()).toBeNull();
    expect(log.snapshot().count).toBe(0);
  });
});
