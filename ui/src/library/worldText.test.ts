import { describe, expect, it } from "vitest";
import { lastPlayedText } from "./worldText";

// Local times, so the tests hold in any time zone.
const now = new Date(2026, 11, 21, 9, 30);
const seconds = (year: number, month: number, day: number, hour = 12, minute = 0) =>
  Math.floor(new Date(year, month, day, hour, minute).getTime() / 1000);

describe("lastPlayedText", () => {
  it("says Today for any time on today's date, early or late", () => {
    expect(lastPlayedText(seconds(2026, 11, 21, 0, 0), now, "en-GB")).toBe("Today");
    expect(lastPlayedText(seconds(2026, 11, 21, 9, 29), now, "en-GB")).toBe("Today");
    expect(lastPlayedText(seconds(2026, 11, 21, 23, 59), now, "en-GB")).toBe("Today");
  });

  it("says Yesterday for the date before, across a month and a year end", () => {
    expect(lastPlayedText(seconds(2026, 11, 20, 23, 59), now, "en-GB")).toBe("Yesterday");
    expect(lastPlayedText(seconds(2026, 11, 20, 0, 0), now, "en-GB")).toBe("Yesterday");
    expect(lastPlayedText(seconds(2026, 10, 30, 22), new Date(2026, 11, 1, 1), "en-GB")).toBe("Yesterday");
    expect(lastPlayedText(seconds(2025, 11, 31, 22), new Date(2026, 0, 1, 1), "en-GB")).toBe("Yesterday");
  });

  it("gives the day and short month for older dates this year, in the locale's order", () => {
    expect(lastPlayedText(seconds(2026, 11, 19, 12), now, "en-GB")).toBe("19 Dec");
    expect(lastPlayedText(seconds(2026, 2, 3, 12), now, "en-GB")).toBe("3 Mar");
    expect(lastPlayedText(seconds(2026, 2, 3, 12), now, "en-US")).toBe("Mar 3");
  });

  it("adds the year for a date in another year", () => {
    expect(lastPlayedText(seconds(2025, 9, 21, 12), now, "en-GB")).toBe("21 Oct 2025");
    expect(lastPlayedText(seconds(2025, 9, 21, 12), now, "en-US")).toBe("Oct 21, 2025");
  });

  it("says nothing for a world never played", () => {
    expect(lastPlayedText(null, now, "en-GB")).toBeNull();
  });
});
