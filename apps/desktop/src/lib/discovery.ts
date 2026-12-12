// The guided discovery review's rules (Discovery Spec §15; UX S-05, W-2; E17-01, owner decisions
// 2026-12-10): which questions to ask, in which groups and order, and how to show a value in
// words. The view only renders what these give it.
import type { DiscoveryField, DiscoveryProfileGetResult } from "@veltrix/ipc-types";

export type Profile = DiscoveryProfileGetResult;
export type Field = DiscoveryField;

/** The question groups, in the order they're asked: at most one screen each. */
export const GROUPS = [
  "which_app",
  "your_app",
  "database",
  "background",
  "migrations",
  "start",
  "settings",
  "image",
] as const;
export type Group = (typeof GROUPS)[number];

/** The group a field belongs to; anything else is about the app itself. */
export function groupOf(field: string): Group {
  if (field === "project.root") return "which_app";
  if (field === "services" || field.startsWith("services.")) return "database";
  if (field.startsWith("processes.workers") || field.startsWith("processes.scheduler") || field === "queue.connection") {
    return "background";
  }
  if (field === "migrations" || field.startsWith("migrations.") || field.startsWith("processes.release_tasks")) {
    return "migrations";
  }
  if (field === "processes.web" || field === "build.script" || field === "build.static_output" || field === "app.type") {
    return "start";
  }
  if (field.startsWith("env.")) return "settings";
  if (field === "php_extensions" || field.startsWith("php.extensions") || field === "build.frontend.script") return "image";
  return "your_app";
}

/** One possible answer, with where the evidence for it is. */
export interface Choice {
  value: unknown;
  /** The value in words. */
  label: string;
  evidence: { file: string; line?: number }[];
}

/**
 * A question. `choose`: pick one of the choices (they came from evidence). `keep`: the value
 * is structured, so the user keeps it as proposed or says it isn't needed; editing it in detail
 * is advanced mode's (E17-02).
 */
export interface Question {
  field: string;
  kind: "choose" | "keep";
  proposed: unknown;
  choices: Choice[];
  reasons: string[];
}

function evidence(because: Field["because"]): Choice["evidence"] {
  return because
    .filter((b) => b.source.file)
    .map((b) => ({ file: b.source.file as string, line: b.source.line ?? undefined }));
}

/** A value in words: lists joined, records as `key: value`, worker-like records by name. */
export function words(value: unknown): string {
  if (value === null || value === undefined) return "";
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  if (Array.isArray(value)) return value.map(words).filter(Boolean).join(", ");
  if (typeof value === "object") {
    const o = value as Record<string, unknown>;
    // Named things (workers, services, release tasks): the name, then the command or engine.
    if (typeof o.name === "string") {
      const detail = Array.isArray(o.command) ? (o.command as unknown[]).join(" ") : (o.engine ?? "");
      return detail ? `${o.name} (${words(detail)})` : o.name;
    }
    return Object.entries(o)
      .map(([k, v]) => `${k}: ${words(v)}`)
      .join(", ");
  }
  return String(value);
}

function same(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** The question for a field the result asks about. */
export function question(field: string, f: Field): Question {
  // The schema types a value as an object, but it can be any JSON value.
  const value = f.value as unknown;
  const choices: Choice[] = f.candidates.map((c) => ({
    value: c.value,
    label: words(c.value),
    evidence: evidence(c.because),
  }));
  if (value !== null && !choices.some((c) => same(c.value, value))) {
    choices.unshift({ value, label: words(value), evidence: evidence(f.because) });
  }
  const structured = typeof value === "object" && value !== null;
  return {
    field,
    kind: choices.length > 1 && !structured ? "choose" : "keep",
    proposed: value,
    choices: choices.length > 1 && !structured ? choices : [],
    reasons: f.reasons,
  };
}

/** The questions to ask, grouped and in order; groups with nothing to ask are left out. */
export function groups(profile: Profile): { group: Group; questions: Question[] }[] {
  const asked = profile.requires_confirmation.filter((k) => profile.fields[k]);
  return GROUPS.map((group) => ({
    group,
    questions: asked
      .filter((k) => groupOf(k) === group)
      .sort()
      .map((k) => question(k, profile.fields[k]!)),
  })).filter((g) => g.questions.length > 0);
}

/** The answer a question starts with: the proposal (or the first choice when there's none). */
export function initialAnswer(q: Question): unknown {
  if (q.kind === "choose") return q.proposed ?? q.choices[0]?.value ?? null;
  return q.proposed;
}

/** What the summary card says: the stack in a few words, from fields that are settled. */
export function summary(profile: Profile): string[] {
  const v = (k: string): unknown => profile.fields[k]?.value;
  const out: string[] = [];
  const framework = profile.summary.framework ?? profile.summary.language;
  if (typeof framework === "string") {
    const version = profile.summary.framework_version;
    out.push(typeof version === "string" ? `${framework} ${version}` : framework);
  }
  for (const k of ["runtime.php.selected", "runtime.node.selected"]) {
    const s = v(k);
    if (typeof s === "string") out.push(`${k.includes("php") ? "PHP" : "Node.js"} ${s}`);
  }
  for (const k of ["package_managers.php", "package_managers.node"]) {
    const s = v(k);
    if (typeof s === "string") out.push(s);
  }
  for (const k of ["build.frontend.tool", "tests.framework"]) {
    const s = v(k);
    if (typeof s === "string") out.push(s);
  }
  const services = v("services");
  if (Array.isArray(services)) {
    for (const s of services) {
      const e = (s as { engine?: unknown }).engine;
      if (typeof e === "string") out.push(e);
    }
  }
  return out;
}

// The advanced field table (UX S-05; E17-02, owner decisions 2026-12-10).

/** Values a field can only take (the configuration schemas' enums). */
export const OPTIONS: Record<string, string[]> = {
  "app.language": ["php", "node"],
  "app.type": ["server", "ssr", "static"],
  framework: [
    "laravel", "php-generic", "express", "fastify", "nestjs", "koa", "node-generic", "nextjs", "nuxt",
    "vite-static", "astro-static", "static-generic",
  ],
  "package_managers.node": ["npm", "pnpm", "yarn"],
  "package_managers.php": ["composer"],
  "services.primary_database": ["mysql", "mariadb", "pgsql", "sqlite"],
  "queue.connection": ["sync", "database", "redis", "sqs", "beanstalkd"],
};

export type Editor = "select" | "text" | "number" | "json";

/** How a field's value is edited: a select for candidates or fixed options, text or number
 *  for simple values, JSON for lists and records. */
export function editorFor(field: string, f: Field): Editor {
  const value = f.value as unknown;
  if (typeof value === "object" && value !== null) return "json";
  if (f.candidates.length > 0 || OPTIONS[field]) return "select";
  if (typeof value === "number") return "number";
  if (typeof value === "boolean") return "select";
  return "text";
}

/** The select's options: the proposal, the candidates, then the fixed options, without repeats. */
export function selectOptions(field: string, f: Field): { value: unknown; label: string }[] {
  const out: { value: unknown; label: string }[] = [];
  const add = (v: unknown) => {
    if (v === null || v === undefined || out.some((o) => same(o.value, v))) return;
    out.push({ value: v, label: words(v) });
  };
  add(f.value as unknown);
  for (const c of f.candidates) add(c.value);
  for (const o of OPTIONS[field] ?? []) add(o);
  if (typeof (f.value as unknown) === "boolean") {
    add(true);
    add(false);
  }
  return out;
}

/** An edit's text as a value, or an error message key when it can't be one. */
export function parseEdit(editor: Editor, text: string): { value: unknown } | { error: "json" | "number" } {
  if (editor === "number") {
    const n = Number(text);
    return text.trim() !== "" && Number.isFinite(n) ? { value: n } : { error: "number" };
  }
  if (editor === "json") {
    try {
      return { value: JSON.parse(text) as unknown };
    } catch {
      return { error: "json" };
    }
  }
  return { value: text.trim() === "" ? null : text };
}

/** The value to edit, as text. */
export function editText(editor: Editor, value: unknown): string {
  if (editor === "json") return JSON.stringify(value ?? null, null, 2);
  if (value === null || value === undefined) return "";
  return String(value);
}

/** Fields discovery asks about whose answer is still missing: no value, and choices to pick from. */
export function unanswered(profile: Profile, edits: Record<string, unknown>): string[] {
  return profile.requires_confirmation.filter((k) => {
    const f = profile.fields[k];
    if (!f) return false;
    const v = k in edits ? edits[k] : (f.value as unknown);
    return v === null && f.candidates.length > 0;
  });
}

/** What saving sends: every edit, and every asked field with its current value. */
export function advancedAnswers(profile: Profile, edits: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = { ...edits };
  for (const k of profile.requires_confirmation) {
    if (!(k in out) && profile.fields[k]) out[k] = profile.fields[k]!.value as unknown;
  }
  return out;
}
