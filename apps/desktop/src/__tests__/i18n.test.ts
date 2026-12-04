// The messages (NFR-20, UX §13.2; E09-08): ICU syntax, plurals, and the pseudo-locale.
import { IntlMessageFormat } from "intl-messageformat";
import { afterEach, describe, expect, it } from "vitest";
import { setLocale, t } from "@/i18n";
import errors from "@veltrix/ipc-types/errors.en.json";
import en from "@/i18n/locales/en.json";

afterEach(() => setLocale("en"));

function leaves(node: unknown, path = ""): [string, string][] {
  if (typeof node === "string") return [[path, node]];
  return Object.entries(node as Record<string, unknown>).flatMap(([k, v]) => leaves(v, path ? `${path}.${k}` : k));
}

describe("the English messages", () => {
  it.each([...leaves(en), ...leaves(errors)])("%s is valid ICU", (_key, message) => {
    expect(message.trim()).not.toBe("");
    expect(() => new IntlMessageFormat(message, "en", undefined, { ignoreTag: true })).not.toThrow();
  });

  it("use ICU plurals and locale number formatting", () => {
    expect(t("shell.jobs.button", { count: 0 })).toBe("No jobs");
    expect(t("shell.jobs.button", { count: 1 })).toBe("1 running");
    expect(t("shell.jobs.button", { count: 1200 })).toBe("1,200 running");
    expect(t("notifications.recovered.interrupted", { count: 1 })).toBe("1 interrupted job is waiting for you");
    expect(t("notifications.recovered.interrupted", { count: 2 })).toBe("2 interrupted jobs are waiting for you");
  });

  it("keep apostrophes and select values", () => {
    expect(t("checks.git.missing")).toBe("Git isn't installed");
    expect(t("checks.git.found", { version: "2.47.0" })).toBe("Git 2.47.0 found");
    expect(t("checks.git.found", { version: "none" })).toBe("Git found");
  });
});

describe("the pseudo-locale", () => {
  it("accents and brackets every message, 30 % longer, keeping values and plurals", () => {
    setLocale("en-XA");
    const text = t("shell.jobs.button", { count: 3 });
    expect(text).toMatch(/^⟦3 ŕ?[^a-z]*/u);
    expect(text).toContain("3 rúññíñg");
    expect(text.endsWith("⟧")).toBe(true);
    expect(text.length).toBeGreaterThan("3 running".length * 1.3);
    expect(t("checks.git.found", { version: "2.47.0" })).toContain("2.47.0");
  });
});
