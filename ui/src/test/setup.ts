import "@testing-library/jest-dom/vitest";
import { cleanup, configure } from "@testing-library/react";
import { afterEach } from "vitest";

// jsdom has no ResizeObserver, and Radix's menus measure their trigger with one. Nothing is laid out in jsdom, so
// an observer that never reports is all a test needs.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

// findBy* and waitFor give up after 1 s by default. On a loaded machine (another gate, Spotlight indexing, the CI
// runner) a screen can take just over that to settle, and the test fails although nothing is wrong. A passing wait
// returns as soon as its check holds, so the longer limit costs only failing runs.
configure({ asyncUtilTimeout: 5_000 });

afterEach(() => {
  cleanup();
});
