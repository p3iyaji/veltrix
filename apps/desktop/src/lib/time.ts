// Times are relative ("3 min ago"), with the absolute time on hover (UX §10.3).
const relative = new Intl.RelativeTimeFormat(undefined, { numeric: "auto", style: "short" });
const absolute = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "medium" });

const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["day", 86_400_000],
  ["hour", 3_600_000],
  ["minute", 60_000],
];

/** "now", "3 min ago", "2 hr ago", "yesterday", … */
export function timeAgo(at: Date, now: Date = new Date()): string {
  const ms = at.getTime() - now.getTime();
  for (const [unit, size] of UNITS) {
    if (Math.abs(ms) >= size) return relative.format(Math.round(ms / size), unit);
  }
  return relative.format(0, "second");
}

/** The full date and time, for a tooltip. */
export function fullTime(at: Date): string {
  return absolute.format(at);
}
