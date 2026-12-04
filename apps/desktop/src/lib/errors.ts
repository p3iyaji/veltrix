// Errors as the user reads them (UX §11.2, FR-15 rule 4; E09-10): what happened, why, and what
// to do, from the error catalogue by `explanation_id`; the code, correlation ID and technical
// message stay available as details. Anything that isn't a catalogued engine error gets a
// plain "Something went wrong" with its message in the details.
import { EngineError } from "@veltrix/ipc-client";
import { toast } from "vue-sonner";
import { i18n, t } from "@/i18n";

export interface Explanation {
  /** What happened. */
  title: string;
  /** Why, in a sentence. */
  why?: string;
  /** What to do. */
  fix?: string;
  /** The catalogue code, e.g. ENGINE_STARTING. */
  code?: string;
  correlationId?: string;
  /** The technical message, for the details. */
  message: string;
  retryable: boolean;
  /** Whether the catalogue knew it. */
  known: boolean;
}

/** The catalogue's rule (Engine Spec §4.6): lower case, first underscore as a dot. */
export function explanationIdOf(code: string): string {
  return code.toLowerCase().replace("_", ".");
}

type ErrorKey = `errors.${string}`;
const has = (key: ErrorKey) => i18n.global.te(key as never, "en");
const text = (key: ErrorKey) => i18n.global.t(key as never);

/** Explains anything a call or action can throw. */
export function explain(e: unknown): Explanation {
  const message = e instanceof Error ? e.message : String(e);
  const engineError = e instanceof EngineError ? e : undefined;
  const data = engineError?.error.data;
  const code = engineError?.code || undefined;
  const id = data?.explanation_id ?? (code ? explanationIdOf(code) : undefined);
  const base = {
    code,
    correlationId: data?.correlation_id,
    message,
    retryable: data?.retryable ?? false,
  };
  if (id && has(`errors.${id}.title`)) {
    return {
      ...base,
      title: text(`errors.${id}.title`),
      why: text(`errors.${id}.why`),
      fix: text(`errors.${id}.fix`),
      known: true,
    };
  }
  return { ...base, title: t("error.unknown.title"), why: t("error.unknown.why"), known: false };
}

/**
 * Shows `e` in a toast: `context` (what the user was doing failed) or the explanation's title,
 * then why and what to do. The details stay out of toasts; screens show them with
 * ErrorExplanation.
 */
export function toastError(e: unknown, context?: string): void {
  const x = explain(e);
  const lines = [context ? t("error.sentence", { text: x.title }) : undefined, x.why, x.fix];
  toast.error(context ?? x.title, { description: lines.filter(Boolean).join(" ") });
}
