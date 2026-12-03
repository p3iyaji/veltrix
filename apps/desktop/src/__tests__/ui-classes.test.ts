// Guards the shadcn-vue components against classes that bypass the tokens (E09-02). Components
// added later with `shadcn-vue add` come with these; restyle them as in the existing ones.
import { describe, expect, it } from "vitest";

const sources = import.meta.glob<string>("../components/ui/**/*.{vue,ts}", {
  query: "?raw",
  import: "default",
  eager: true,
});
const files = Object.entries(sources).map(([name, text]) => ({ name, text }));

const rules: [RegExp, string][] = [
  [/(?<![\w-])dark:/, "dark: overrides (the tokens switch with the OS)"],
  [/(?<![\w-])focus(-visible)?:(ring|outline)-/, "own focus rings (main.css draws the one focus ring)"],
  [/(?<![\w-])ring-offset-/, "ring offsets (main.css draws the focus gap)"],
  [/(?<![\w-])shadow-(2xs|xs|sm|md|lg|xl|2xl)\b/, "shadows other than shadow-overlay"],
  [/(?<![\w-])text-white\b/, "hard-coded white text"],
  [/(?<![\w-])duration-([3-9]\d\d|\d{4,})\b/, "motion over 200 ms"],
  [/(?<![\w-])(text|bg|border)-(gray|slate|zinc|neutral|red|blue|green)-\d/, "Tailwind palette colours"],
  [/(?<![\w-])(bg|text|border)-base\b(?!-)/, "bg-base (use bg-background; text-base is a size)"],
  [/from "cn"/, "the npm package `cn` (use @/lib/utils)"],
];

describe("ui components", () => {
  it("are present", () => {
    expect(files.length).toBeGreaterThan(50);
  });

  it.each(rules)("use no %s", (pattern) => {
    expect(files.filter((f) => pattern.test(f.text)).map((f) => f.name)).toEqual([]);
  });
});
