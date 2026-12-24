import { createConnection } from "node:net";

// What AppKit reports for each key on a US keyboard: its key code, the character it gives and its modifier flags.
// The arrows' characters and flags are NSEvent's own.
const SHIFT = 1 << 17;
const ARROW = (1 << 21) | (1 << 23);
const KEYS = {
  Tab: [48, 0x09, 0],
  "Shift+Tab": [48, 0x19, SHIFT],
  Enter: [36, 0x0d, 0],
  Space: [49, 0x20, 0],
  Escape: [53, 0x1b, 0],
  ArrowDown: [125, 0xf701, ARROW],
  ArrowUp: [126, 0xf700, ARROW],
} as const;

export type Key = keyof typeof KEYS;

// The key codes of a to z.
const LETTERS = [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];

function request(message: string): Promise<string> {
  return new Promise((resolve, reject) => {
    let answer = "";
    const socket = createConnection(process.env.BMAC_E2E_KEYS_SOCKET ?? "");
    socket.setTimeout(10_000, () => socket.destroy(new Error("the app did not answer within 10 s")));
    socket.on("connect", () => socket.write(message));
    socket.on("data", (data) => (answer += data));
    socket.on("error", reject);
    socket.on("close", () => resolve(answer));
  });
}

async function send(name: string, code: number, character: number, flags: number) {
  const answer = await request(`${code} ${flags} ${character}`);
  if (answer !== "ok") throw new Error(`could not press ${name}: ${answer || "the app closed the connection"}`);
}

/**
 * Presses and releases a key in the app's window as a keyboard does, so the page's own default actions run: Tab moves
 * focus, Enter and Space press a button. `browser.keys` can't do that, as it only dispatches the page's key events.
 */
export async function press(key: Key) {
  const [code, character, flags] = KEYS[key];
  await send(key, code, character, flags);
}

/** Types lower-case letters and spaces, one key press each. */
export async function type(text: string) {
  for (const letter of text) {
    if (letter === " ") await press("Space");
    else {
      const code = LETTERS[letter.charCodeAt(0) - 97];
      if (code === undefined) throw new Error(`type() has no key for "${letter}"`);
      await send(letter, code, letter.charCodeAt(0), 0);
    }
  }
}

/** Fails when the app under test has been the active one, which e2e/background.m is there to prevent. */
export async function requireBackground() {
  const answer = await request("was active");
  if (answer !== "no") throw new Error("the app under test became the active app, so it took the keyboard");
}
