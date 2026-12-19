/** How many of a game's newest lines the launcher keeps. */
export const MAX_LOG_LINES = 5000;

/** The lines of one `log` event. A view renders a chunk once, so a new event never redraws the lines before it. */
export type LogChunk = { id: number; lines: readonly string[] };

/** The kept lines, oldest first, and how many there are. Replaced, never changed, on each change. */
export type LogSnapshot = { chunks: readonly LogChunk[]; count: number };

const EMPTY: LogSnapshot = { chunks: [], count: 0 };

/**
 * The log of the game this app started last: whose game it is, and its newest {@link MAX_LOG_LINES} lines. It lives
 * with the game session rather than a view, so collapsing Details or switching profiles keeps the lines. Views read
 * it through `useSyncExternalStore`, so only the open log redraws when lines arrive.
 */
export class GameLog {
  private profileId: string | null = null;
  private run: number | null = null;
  private current: LogSnapshot = EMPTY;
  private nextId = 0;
  private readonly listeners = new Set<() => void>();

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  snapshot = () => this.current;

  /** The profile whose game runs or last ran, or null before the first game and after a Play. */
  owner = () => this.profileId;

  /** Starts the log of `run`, a game of `profileId`. A run already begun keeps its lines. */
  begin(profileId: string, run: number) {
    if (this.run === run && this.profileId === profileId) return;
    this.profileId = profileId;
    this.run = run;
    this.current = EMPTY;
    this.notify();
  }

  /** Forgets the last game's log; lines arriving before the next {@link begin} are dropped. */
  clear() {
    if (this.profileId === null && this.current === EMPTY) return;
    this.profileId = null;
    this.run = null;
    this.current = EMPTY;
    this.notify();
  }

  append(lines: readonly string[]) {
    if (this.profileId === null || lines.length === 0) return;
    const chunks = [...this.current.chunks, { id: this.nextId++, lines: [...lines] }];
    let count = this.current.count + lines.length;
    let drop = 0;
    for (const front of chunks) {
      const excess = count - MAX_LOG_LINES;
      if (excess <= 0) break;
      if (front.lines.length <= excess) {
        count -= front.lines.length;
        drop += 1;
      } else {
        chunks[drop] = { id: front.id, lines: front.lines.slice(excess) };
        count = MAX_LOG_LINES;
        break;
      }
    }
    this.current = { chunks: drop > 0 ? chunks.slice(drop) : chunks, count };
    this.notify();
  }

  private notify() {
    for (const listener of this.listeners) listener();
  }
}
