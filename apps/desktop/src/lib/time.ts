// Times are relative ("3 min ago"), with the absolute time on hover (UX §10.3), in the UI's
// locale (UX §13.2; E09-08), so a date never mixes languages with the text around it.
import { locale } from "@/i18n";

const formatters = new Map<string, { relative: Intl.RelativeTimeFormat; absolute: Intl.DateTimeFormat }>();
function formatter() {
  const l = locale();
  let f = formatters.get(l);
  if (!f) {
    f = {
      relative: new Intl.RelativeTimeFormat(l, { numeric: "auto", style: "short" }),
      absolute: new Intl.DateTimeFormat(l, { dateStyle: "medium", timeStyle: "medium" }),
    };
    formatters.set(l, f);
  }
  return f;
}

const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["day", 86_400_000],
  ["hour", 3_600_000],
  ["minute", 60_000],
];

/** "now", "3 min ago", "2 hr ago", "yesterday", … */
export function timeAgo(at: Date, now: Date = new Date()): string {
  const ms = at.getTime() - now.getTime();
  for (const [unit, size] of UNITS) {
    if (Math.abs(ms) >= size) return formatter().relative.format(Math.round(ms / size), unit);
  }
  return formatter().relative.format(0, "second");
}

/** The full date and time, for a tooltip. */
export function fullTime(at: Date): string {
  return formatter().absolute.format(at);
}
