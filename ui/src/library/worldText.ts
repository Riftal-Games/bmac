/** The Worlds panel's line when the list can't load. */
export const WORLDS_FAILED = "Couldn't load worlds";

function sameDay(a: Date, b: Date): boolean {
  return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
}

/**
 * When a world was last played, `seconds` after the Unix epoch, as the Worlds panel says it: "Today", "Yesterday",
 * else the day and short month in `locale`'s order, with the year when it is not `now`'s year. Null for a world never
 * played. Days are local calendar days.
 */
export function lastPlayedText(seconds: number | null, now: Date, locale: string): string | null {
  if (seconds === null) return null;
  const played = new Date(seconds * 1000);
  if (sameDay(played, now)) return "Today";
  if (sameDay(played, new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1))) return "Yesterday";
  return new Intl.DateTimeFormat(locale, {
    day: "numeric",
    month: "short",
    year: played.getFullYear() === now.getFullYear() ? undefined : "numeric",
  }).format(played);
}
