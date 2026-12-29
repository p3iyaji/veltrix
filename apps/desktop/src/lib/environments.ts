import { t } from "@/i18n";

/** Environment kinds, in the order the screens offer them (Config Spec §5.3). */
export const KINDS = ["production", "staging", "testing", "development", "local"] as const;
export type Kind = (typeof KINDS)[number];

export const KIND_LABELS: Readonly<Record<Kind, string>> = {
  get production() { return t("environments.kinds.production"); },
  get staging() { return t("environments.kinds.staging"); },
  get testing() { return t("environments.kinds.testing"); },
  get development() { return t("environments.kinds.development"); },
  get local() { return t("environments.kinds.local"); },
};

export function kindLabel(kind: string | null | undefined): string {
  return (kind && KIND_LABELS[kind as Kind]) || (kind ?? "");
}

export const METHODS = ["compose", "release_directory", "static"] as const;
export const METHOD_LABELS: Readonly<Record<(typeof METHODS)[number], string>> = {
  get compose() { return t("environments.methods.compose"); },
  get release_directory() { return t("environments.methods.release_directory"); },
  get static() { return t("environments.methods.static"); },
};

/**
 * The policies the Policies tab edits (Config Spec §5.3.1), each with its values. `path` is
 * where it lives under `policies`.
 */
export interface PolicyField {
  key: string;
  path: string[];
  readonly label: string;
  values: readonly (string | boolean)[];
}

const CHECK = ["block", "warn", "ignore"] as const;

export const POLICIES: readonly PolicyField[] = [
  { key: "require_approval", path: ["require_approval"], get label() { return t("environments.policies.require_approval"); }, values: [true, false] },
  { key: "tests_not_run", path: ["tests_not_run"], get label() { return t("environments.policies.tests_not_run"); }, values: CHECK },
  { key: "tests_failed", path: ["tests_failed"], get label() { return t("environments.policies.tests_failed"); }, values: CHECK },
  { key: "vulnerabilities", path: ["vulnerabilities", "block_at"], get label() { return t("environments.policies.vulnerabilities"); }, values: ["critical", "high", "moderate", "low", "never"] },
  { key: "audit_not_run", path: ["audit_not_run"], get label() { return t("environments.policies.audit_not_run"); }, values: CHECK },
  { key: "missing_secrets", path: ["missing_secrets"], get label() { return t("environments.policies.missing_secrets"); }, values: CHECK },
  { key: "key_drift", path: ["key_drift"], get label() { return t("environments.policies.key_drift"); }, values: CHECK },
  { key: "destructive_migrations", path: ["destructive_migrations"], get label() { return t("environments.policies.destructive_migrations"); }, values: ["block", "require_approval_and_backup", "warn"] },
  { key: "unknown_risk_migrations", path: ["unknown_risk_migrations"], get label() { return t("environments.policies.unknown_risk_migrations"); }, values: ["require_approval", "warn"] },
  { key: "unpinned_images", path: ["unpinned_images"], get label() { return t("environments.policies.unpinned_images"); }, values: CHECK },
  { key: "downtime_restart", path: ["downtime_restart"], get label() { return t("environments.policies.downtime_restart"); }, values: ["require_approval", "warn", "ignore"] },
];

const VALUE_LABELS: Readonly<Record<string, string>> = {
  get true() { return t("environments.values.yes"); },
  get false() { return t("environments.values.no"); },
  get block() { return t("environments.values.block"); },
  get warn() { return t("environments.values.warn"); },
  get ignore() { return t("environments.values.ignore"); },
  get critical() { return t("environments.values.critical"); },
  get high() { return t("environments.values.high"); },
  get moderate() { return t("environments.values.moderate"); },
  get low() { return t("environments.values.low"); },
  get never() { return t("environments.values.never"); },
  get require_approval() { return t("environments.values.require_approval"); },
  get require_approval_and_backup() { return t("environments.values.require_approval_and_backup"); },
};

export function valueLabel(v: unknown): string {
  return VALUE_LABELS[String(v)] ?? String(v);
}

/** A plain copy of a JSON document, also of a Vue reactive one (structuredClone can't copy those). */
export function copyJson<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}

/** The value at `path` in `obj`, or undefined. */
export function at(obj: unknown, path: readonly string[]): unknown {
  let v: unknown = obj;
  for (const k of path) {
    if (!v || typeof v !== "object") return undefined;
    v = (v as Record<string, unknown>)[k];
  }
  return v;
}

/**
 * `obj` with `path` set to `value`, or removed when `value` is undefined; emptied parents are
 * removed too, so a policy put back to its default leaves no trace in the file.
 */
export function setAt(obj: Record<string, unknown>, path: readonly string[], value: unknown): Record<string, unknown> {
  const out = copyJson(obj);
  const parents: Record<string, unknown>[] = [out];
  let cur = out;
  for (const k of path.slice(0, -1)) {
    const next = cur[k];
    if (!next || typeof next !== "object") {
      if (value === undefined) return out;
      cur[k] = {};
    }
    cur = cur[k] as Record<string, unknown>;
    parents.push(cur);
  }
  const last = path[path.length - 1]!;
  if (value === undefined) delete cur[last];
  else cur[last] = value;
  for (let i = parents.length - 1; i > 0; i--) {
    if (Object.keys(parents[i]!).length === 0) delete parents[i - 1]![path[i - 1]!];
  }
  return out;
}
