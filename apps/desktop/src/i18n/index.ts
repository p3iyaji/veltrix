// The UI's strings (NFR-20, UX §13.2; E09-08): every user-facing string lives in a message file,
// English first. Messages use ICU MessageFormat (plurals, select), compiled by FormatJS
// intl-messageformat through vue-i18n's custom compiler hook, so nothing is evaluated at run
// time and the CSP needs no unsafe-eval (owner decisions 2026-12-04).
import { IntlMessageFormat } from "intl-messageformat";
import { type MessageCompiler, type MessageContext, createI18n } from "vue-i18n";
import errors from "@veltrix/ipc-types/errors.en.json";
import ui from "./locales/en.json";

// The UI's own messages, and the error explanations generated from the engine's catalogue
// (schemas/ipc/error-catalogue.json, by `pnpm generate:ipc`; E09-10).
const en = { ...ui, ...errors };
export type MessageSchema = typeof en;
/**
 * The UI's languages. `en-XA` is a pseudo-locale for testing: English with accents, brackets
 * and 30 % more length, so text that skipped the messages, or a layout that can't grow,
 * shows up (UX §13.2). It is never offered to users.
 */
export const LOCALES = ["en", "en-XA"] as const;
export type Locale = (typeof LOCALES)[number];
export const PSEUDO_LOCALE = "en-XA";

// The parts of an ICU message AST (FormatJS) that hold text: literals (0), select (5),
// plural (6) options and tags (8).
type Part = { type: number; value?: unknown; options?: Record<string, { value: Part[] }>; children?: Part[] };

const ACCENTS: Record<string, string> = {
  a: "á", e: "é", i: "í", o: "ó", u: "ú", y: "ý", c: "ç", n: "ñ", s: "š", z: "ž",
  A: "Á", E: "É", I: "Í", O: "Ó", U: "Ú", Y: "Ý", C: "Ç", N: "Ñ", S: "Š", Z: "Ž",
};

function pseudoParts(parts: Part[]): Part[] {
  return parts.map((part) => {
    if (part.type === 0 && typeof part.value === "string") {
      return { ...part, value: part.value.replace(/[a-zA-Z]/g, (c) => ACCENTS[c] ?? c) };
    }
    if (part.options) {
      const options = Object.fromEntries(
        Object.entries(part.options).map(([k, o]) => [k, { ...o, value: pseudoParts(o.value) }]),
      );
      return { ...part, options };
    }
    if (part.children) return { ...part, children: pseudoParts(part.children) };
    return part;
  });
}

/** `message` as the pseudo-locale shows it: ⟦áççéñţéð, 30 % longer~~~⟧. */
function pseudoAst(message: string): Part[] {
  const parts = pseudoParts(new IntlMessageFormat(message, "en", undefined, { ignoreTag: true }).getAst() as Part[]);
  const padding = "~".repeat(Math.ceil(message.length * 0.3));
  return [{ type: 0, value: "⟦" }, ...parts, { type: 0, value: `${padding}⟧` }];
}

/**
 * Compiles an ICU message once; the result formats it with the call's named values. A value
 * may be a VNode (from `<i18n-t>` slots), so the result may be an array of parts.
 */
export const messageCompiler: MessageCompiler = (message, { locale, key, onError }) => {
  if (typeof message !== "string") {
    onError?.(Object.assign(new Error(`${key}: only ICU strings are supported`), { code: 0 }) as never);
    return () => key;
  }
  const source = locale === PSEUDO_LOCALE ? (pseudoAst(message) as never) : message;
  const formatter = new IntlMessageFormat(source, locale === PSEUDO_LOCALE ? "en" : locale, undefined, {
    ignoreTag: true,
  });
  return (ctx: MessageContext) => formatter.format(ctx.values as Record<string, unknown>) as never;
};

export const i18n = createI18n<[MessageSchema], Locale, false>({
  legacy: false,
  locale: "en",
  fallbackLocale: "en",
  messages: { en, "en-XA": en },
  messageCompiler,
  // A missing key is a bug: the lint rule and the tests catch it, so don't warn at run time.
  missingWarn: false,
  fallbackWarn: false,
});

/** For code outside components: stores, libraries and the router. */
export const t = i18n.global.t;

/** The locale for Intl formatters (dates, numbers, sizes), the same as the UI's. */
export function locale(): string {
  return i18n.global.locale.value === PSEUDO_LOCALE ? "en" : i18n.global.locale.value;
}

/** Switches the UI's language, and the page's `lang` for assistive technology (WCAG 3.1.1). */
export function setLocale(next: Locale): void {
  i18n.global.locale.value = next;
  if (typeof document !== "undefined") document.documentElement.lang = locale();
}
