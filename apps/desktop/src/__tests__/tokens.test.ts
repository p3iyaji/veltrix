// Contrast checks for the design tokens (E09-02, UX §12.1). tokens.css is the only source of
// the values, so these tests read it rather than a copy.
import { describe, expect, it } from "vitest";
import css from "../styles/tokens.css?raw";

function block(source: string): Record<string, string> {
  const vars: Record<string, string> = {};
  for (const [, name, value] of source.matchAll(/--vx-([\w-]+):\s*([^;]+);/g)) {
    vars[name!] = value!.trim();
  }
  return vars;
}

const darkStart = css.indexOf("@media (prefers-color-scheme: dark)");
const light = block(css.slice(0, darkStart));
const modes = { light, dark: { ...light, ...block(css.slice(darkStart)) } };

function luminance(hex: string): number {
  const m = /^#([0-9a-f]{6})$/i.exec(hex);
  if (!m) throw new Error(`not a #rrggbb colour: ${hex}`);
  const [r, g, b] = [0, 2, 4].map((i) => {
    const c = parseInt(m[1]!.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
}

function ratio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi! + 0.05) / (lo! + 0.05);
}

const surfaces = ["bg-sunken", "bg-base", "bg-raised", "bg-control", "bg-selected"];
const statuses = ["success", "danger", "warning", "neutral", "info", "progress"];

/** [foreground, background, minimum]: 4.5 for text (WCAG 1.4.3), 3 for non-text (1.4.11). */
const pairs: [string, string, number][] = [
  ...["text-primary", "text-secondary", "text-code", "brand-link"].flatMap((fg) =>
    surfaces.map((bg): [string, string, number] => [fg, bg, 4.5]),
  ),
  ["brand-on-primary", "brand-primary", 4.5],
  ["brand-on-primary", "brand-primary-hover", 4.5],
  ...statuses.map((s): [string, string, number] => [`status-${s}-fg`, `status-${s}-bg`, 4.5]),
  ...["env-local-fg", "env-staging-fg"].flatMap((fg) =>
    ["bg-sunken", "bg-base", "bg-raised"].map((bg): [string, string, number] => [fg, bg, 4.5]),
  ),
  ["env-production-fg", "env-production-bg", 4.5],
  ["env-production-action-fg", "env-production-action-bg", 4.5],
  // The next-action card: brand.navy on light, bg.selected on dark.
  ...["next-text", "next-text-secondary", "next-accent"].map(
    (fg): [string, string, number] => [fg, "next-bg", 4.5],
  ),
  // Tooltips invert the page: bg.base text on a text.primary fill.
  ["bg-base", "text-primary", 4.5],
  // The focus ring sits on its bg.raised gap whatever is behind it (owner decision 2026-12-03).
  ["focus-ring", "focus-gap", 3],
  // Unchecked checkbox, radio and switch outlines use text.secondary.
  ...surfaces.map((bg): [string, string, number] => ["text-secondary", bg, 3]),
  ["bg-raised", "brand-primary", 3], // switch thumb on a checked track
  ["bg-raised", "text-secondary", 3], // switch thumb on an unchecked track
];

function resolve(vars: Record<string, string>, name: string): string {
  const value = vars[name];
  if (value === undefined) throw new Error(`no token --vx-${name}`);
  const ref = /^var\(--vx-([\w-]+)\)$/.exec(value);
  return ref ? resolve(vars, ref[1]!) : value;
}

describe.each(Object.entries(modes))("%s tokens", (_mode, vars) => {
  it.each(pairs)("%s on %s reaches %s:1", (fg, bg, min) => {
    expect(ratio(resolve(vars, fg), resolve(vars, bg))).toBeGreaterThanOrEqual(min);
  });
});

describe("tokens.css", () => {
  it("gives dark mode a value for every colour light mode has", () => {
    const dark = block(css.slice(darkStart));
    const shared = ["brand-navy", "env-local-swatch", "env-staging-swatch", "focus-ring", "focus-gap"];
    shared.push("next-text", "next-text-secondary", "next-accent");
    const missing = Object.keys(light).filter(
      (k) => !(k in dark) && !shared.includes(k) && /^#/.test(light[k]!),
    );
    expect(missing).toEqual([]);
  });

  it("matches the UX §12.1 table for spot-checked values", () => {
    expect(modes.dark["bg-base"]).toBe("#070b18");
    expect(modes.light["brand-accent"]).toBe("#0891b2");
    expect(modes.dark["env-production-action-bg"]).toBe("#ea7a2b");
  });
});
