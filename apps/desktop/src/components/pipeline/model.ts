// The pipeline editor's model (UX §12.3; spike S7; E21-01, E21-02, owner decisions
// 2026-12-18): the only owner of the pipeline being edited (a draft of pipeline.json), its
// stages' DAG layers, the selection and keyboard navigation, node positions, and the edits
// (add, delete, connect, disconnect) with a 200-step undo history. It knows nothing of Vue
// Flow, so the graph library can be replaced (ADR-003). Drafts live per project for the
// app's session (draftFor); Save comes with E21-06.
import { computed, ref, shallowRef } from "vue";

export interface Stage {
  id: string;
  name: string;
  type: string;
  dependsOn: string[];
  raw: Record<string, unknown>;
}

export interface Point {
  x: number;
  y: number;
}

export type Positions = Record<string, Point>;

/** Above this many stages, the editor opens in the list view (UX §12.3). */
export const LIST_FIRST = 100;
/** From this many stages, the graph gets a minimap (UX §12.3). */
export const MINIMAP_FROM = 12;
/** A stage's box in the graph. */
export const NODE_WIDTH = 200;
export const NODE_HEIGHT = 56;
/** Undo keeps this many steps (spike S7). */
export const HISTORY = 200;

/** The stage types, in the order the Add stage picker lists them. */
export const STAGE_TYPES = [
  "dependency_install",
  "static_analysis",
  "test",
  "vulnerability_audit",
  "custom",
  "compatibility_check",
  "static_build",
  "image_build",
  "manual_approval",
  "deployment",
] as const;

/** A new stage's ID before it's made unique (`^[a-z][a-z0-9-]{0,62}$`). */
const BASE_ID: Record<string, string> = {
  dependency_install: "install",
  static_analysis: "lint",
  test: "tests",
  vulnerability_audit: "audit",
  custom: "custom",
  compatibility_check: "compatibility",
  static_build: "build",
  image_build: "build",
  manual_approval: "approval",
  deployment: "deploy",
};


/** Stages as the editor knows them, from a parsed pipeline.json (which may not be valid). */
export function stagesOf(pipeline: unknown): Stage[] {
  const list = (pipeline as { stages?: unknown })?.stages;
  if (!Array.isArray(list)) return [];
  const seen = new Set<string>();
  const out: Stage[] = [];
  for (const s of list) {
    if (!s || typeof s !== "object") continue;
    const raw = s as Record<string, unknown>;
    const id = typeof raw.id === "string" ? raw.id : "";
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const deps = Array.isArray(raw.depends_on) ? raw.depends_on.filter((d): d is string => typeof d === "string") : [];
    out.push({
      id,
      name: typeof raw.name === "string" && raw.name ? raw.name : id,
      type: typeof raw.type === "string" ? raw.type : "",
      dependsOn: deps,
      raw,
    });
  }
  // Dependencies on stages that don't exist are dropped from the graph (the findings say so).
  for (const s of out) s.dependsOn = s.dependsOn.filter((d) => seen.has(d) && d !== s.id);
  return out;
}

/**
 * The DAG's layers in run order: each stage one layer after its latest dependency, in file
 * order within a layer. Stages in a cycle (which the rules refuse) go in a last layer.
 */
export function layersOf(stages: Stage[]): string[][] {
  const depth = new Map<string, number>();
  const byId = new Map(stages.map((s) => [s.id, s]));
  const path: string[] = [];
  const cyclic = new Set<string>();
  const visit = (id: string): number => {
    const known = depth.get(id);
    if (known !== undefined) return known;
    const at = path.indexOf(id);
    if (at >= 0) {
      // Every stage on the loop is in the cycle.
      for (const c of path.slice(at)) cyclic.add(c);
      return 0;
    }
    path.push(id);
    let d = 0;
    for (const dep of byId.get(id)?.dependsOn ?? []) d = Math.max(d, visit(dep) + 1);
    path.pop();
    depth.set(id, d);
    return d;
  };
  for (const s of stages) visit(s.id);
  const layers: string[][] = [];
  for (const s of stages) {
    if (cyclic.has(s.id)) continue;
    const d = depth.get(s.id) ?? 0;
    (layers[d] ??= []).push(s.id);
  }
  const compact = layers.filter((l) => l && l.length);
  if (cyclic.size) compact.push(stages.filter((s) => cyclic.has(s.id)).map((s) => s.id));
  return compact;
}


export type Direction = "left" | "right" | "up" | "down";

/** What the editor says (announced, or shown as a refusal): a message code and its values,
 * translated by the screen, so the model needs no strings of its own. */
export type Message =
  | { code: "selected"; name: string }
  | { code: "added"; id: string }
  | { code: "deleted"; name: string }
  | { code: "connected"; from: string; to: string }
  | { code: "disconnected"; from: string; to: string }
  | { code: "changed"; id: string; field: string }
  | { code: "renamed"; from: string; to: string }
  | { code: "retyped"; id: string; type: string; dropped: string[] }
  | { code: "bad_id"; id: string }
  | { code: "id_taken"; id: string }
  | { code: "fixed"; rule: string }
  | { code: "changedPipeline"; field: string }
  | { code: "undone"; what: Message }
  | { code: "redone"; what: Message }
  | { code: "no_stage" }
  | { code: "self" }
  | { code: "duplicate"; from: string; to: string }
  | { code: "loop"; from: string; to: string };

const BASE_FIELDS = ["id", "type", "name", "description", "depends_on", "timeout", "when", "allow_failure"];
const CONTAINER_FIELDS = [
  "image", "commands", "workdir", "env", "secrets", "services", "cache", "artifacts", "reports",
  "network", "resources", "retry", "runner",
];
/** The fields each stage type may have (pipeline.schema.json). */
export const FIELDS: Record<string, readonly string[]> = {
  dependency_install: [...BASE_FIELDS, ...CONTAINER_FIELDS],
  static_analysis: [...BASE_FIELDS, ...CONTAINER_FIELDS],
  test: [...BASE_FIELDS, ...CONTAINER_FIELDS],
  vulnerability_audit: [...BASE_FIELDS, ...CONTAINER_FIELDS],
  custom: [...BASE_FIELDS, ...CONTAINER_FIELDS],
  static_build: [...BASE_FIELDS, ...CONTAINER_FIELDS, "output"],
  compatibility_check: [...BASE_FIELDS, "level", "targets", "commands", "retry", "resources"],
  image_build: [...BASE_FIELDS, "dockerfile", "context", "target", "build_secrets", "sbom", "retry", "resources"],
  deployment: [...BASE_FIELDS, "environment", "release_from"],
  manual_approval: [...BASE_FIELDS, "approval"],
};

/** A stage ID's rule (common.schema.json `identifier`). */
export const ID_PATTERN = /^[a-z][a-z0-9-]{0,62}$/;

/** Whether a field value is empty, and so left out of the file. */
function empty(v: unknown): boolean {
  if (v === undefined || v === null || v === "") return true;
  if (Array.isArray(v)) return v.length === 0;
  if (typeof v === "object") return Object.keys(v as object).length === 0;
  return false;
}

/** `obj` with `value` at `path` (left out when empty, with any parent left empty). */
function setIn(obj: Record<string, unknown>, path: string[], value: unknown): Record<string, unknown> {
  const [head, ...rest] = path;
  const out = { ...obj };
  if (!head) return out;
  const next = rest.length
    ? setIn((obj[head] && typeof obj[head] === "object" && !Array.isArray(obj[head]) ? obj[head] : {}) as Record<string, unknown>, rest, value)
    : value;
  if (empty(next)) delete out[head];
  else out[head] = next;
  return out;
}

/** An engine fix (Config Spec §7) the editor can apply to pipeline.json. */
export interface Fix {
  kind: string;
  pointer: string;
  value?: unknown;
  to?: string;
}

/** The kinds of fix that apply to pipeline.json; others (environment files) aren't offered. */
export const FIX_KINDS = ["add", "replace", "rename"] as const;

/** An RFC 6901 pointer's segments. */
export function segments(pointer: string): string[] {
  if (!pointer.startsWith("/")) return [];
  return pointer.slice(1).split("/").map((s) => s.replace(/~1/g, "/").replace(/~0/g, "~"));
}

/** `doc` with `fix` applied, or null when it doesn't fit (the draft changed under it). */
export function applyTo(doc: unknown, fix: Fix): unknown | null {
  if (!(FIX_KINDS as readonly string[]).includes(fix.kind)) return null;
  const path = segments(fix.pointer);
  if (!path.length) return null;
  const root = structuredClone(doc) as Record<string, unknown>;
  let parent: unknown = root;
  for (const k of path.slice(0, -1)) {
    parent = Array.isArray(parent) ? parent[Number(k)] : (parent as Record<string, unknown> | undefined)?.[k];
    if (!parent || typeof parent !== "object") return null;
  }
  const last = path.at(-1)!;
  if (Array.isArray(parent)) {
    const i = last === "-" ? parent.length : Number(last);
    if (!Number.isInteger(i) || i < 0 || i > parent.length) return null;
    if (fix.kind === "add") parent.splice(i, 0, structuredClone(fix.value));
    else if (fix.kind === "replace" && i < parent.length) parent[i] = structuredClone(fix.value);
    else return null;
    return root;
  }
  const obj = parent as Record<string, unknown>;
  if (fix.kind === "add" || fix.kind === "replace") {
    if (fix.kind === "replace" && !(last in obj)) return null;
    obj[last] = structuredClone(fix.value);
    return root;
  }
  // rename: the field at the pointer moves to `to`.
  if (!fix.to || !(last in obj) || fix.to in obj) return null;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(obj)) out[k === last ? fix.to : k] = v;
  for (const k of Object.keys(obj)) delete obj[k];
  Object.assign(obj, out);
  return root;
}

type Pipeline = Record<string, unknown>;
type RawStage = Record<string, unknown>;

interface Snapshot {
  pipeline: Pipeline | null;
  positions: Positions;
  selected: string | null;
  /** What the edit that followed did, for "Undone: …". */
  label: Message;
}

function rawStages(p: Pipeline | null): RawStage[] {
  const list = p?.stages;
  return Array.isArray(list) ? (list.filter((s) => s && typeof s === "object") as RawStage[]) : [];
}

function depsOf(s: RawStage): string[] {
  return Array.isArray(s.depends_on) ? s.depends_on.filter((d): d is string => typeof d === "string") : [];
}

/** The editor's state for one pipeline. */
export function usePipelineModel() {
  const pipeline = shallowRef<Pipeline | null>(null);
  /** The file as last loaded or saved (canonical JSON), to tell a draft and a change on disk. */
  const base = ref("");
  /** The positions as last loaded or saved, to tell whether the layout needs saving. */
  const positionsBase = ref("");
  const positions = ref<Positions>({});
  const selected = ref<string | null>(null);
  /** The last thing to announce (a live region reads it). */
  const announcement = shallowRef<Message | null>(null);
  const past = shallowRef<Snapshot[]>([]);
  const future = shallowRef<Snapshot[]>([]);

  const stages = computed(() => stagesOf(pipeline.value));
  const layers = computed(() => layersOf(stages.value));
  const byId = computed(() => new Map(stages.value.map((s) => [s.id, s])));
  const edges = computed(() =>
    stages.value.flatMap((s) => s.dependsOn.map((d) => ({ id: `${d}->${s.id}`, source: d, target: s.id }))),
  );
  /** Stages in run order: layer by layer. */
  const ordered = computed(() => layers.value.flat().map((id) => byId.value.get(id)!).filter(Boolean));
  const loaded = computed(() => pipeline.value !== null);
  /** The pipeline differs from the file it was loaded from. */
  const dirty = computed(() => loaded.value && JSON.stringify(pipeline.value) !== base.value);
  /** Stages were moved or tidied since the layout was loaded or saved. */
  const layoutDirty = computed(() => loaded.value && JSON.stringify(positions.value) !== positionsBase.value);
  const canUndo = computed(() => past.value.length > 0);
  const canRedo = computed(() => future.value.length > 0);

  function say(m: Message) {
    announcement.value = m;
  }

  function load(file: unknown, layout: Positions | null, autoLayout: (s: Stage[]) => Positions) {
    pipeline.value = file && typeof file === "object" ? structuredClone(file as Pipeline) : { stages: [] };
    base.value = JSON.stringify(pipeline.value);
    past.value = [];
    future.value = [];
    const known = layout && stages.value.every((s) => layout[s.id]) ? layout : null;
    // Layout once: the file's positions, else an automatic layout (Config Spec §8.3).
    positions.value = known ? { ...known } : autoLayout(stages.value);
    positionsBase.value = JSON.stringify(positions.value);
    if (selected.value && !byId.value.has(selected.value)) selected.value = null;
  }

  /** The draft as it was just saved: it becomes the base, and undo stays available. */
  function markSaved() {
    base.value = JSON.stringify(pipeline.value);
    positionsBase.value = JSON.stringify(positions.value);
  }

  /** The pipeline the draft started from (for Save's check against the file on disk). */
  function baseValue(): unknown {
    return base.value ? JSON.parse(base.value) : null;
  }

  /** Whether `file` (from disk) is still what the draft started from. */
  function sameBase(file: unknown): boolean {
    return JSON.stringify(file) === base.value;
  }

  /** Tidy up: lay out again from scratch, on request only. */
  function tidy(autoLayout: (s: Stage[]) => Positions) {
    positions.value = autoLayout(stages.value);
  }

  function move(id: string, to: Point) {
    if (byId.value.has(id)) positions.value = { ...positions.value, [id]: to };
  }

  function select(id: string | null) {
    selected.value = id && byId.value.has(id) ? id : null;
    const s = selected.value ? byId.value.get(selected.value) : undefined;
    if (s) say({ code: "selected", name: s.name });
  }

  // ---- Edits ----

  function snapshot(label: Message): Snapshot {
    return { pipeline: pipeline.value, positions: positions.value, selected: selected.value, label };
  }

  /** Makes `next` the pipeline, keeping the step before it for undo. */
  function commit(label: Message, next: Pipeline, nextPositions = positions.value, nextSelected = selected.value) {
    past.value = [...past.value, snapshot(label)].slice(-HISTORY);
    future.value = [];
    pipeline.value = next;
    positions.value = nextPositions;
    selected.value = nextSelected && byId.value.has(nextSelected) ? nextSelected : null;
    say(label);
  }

  function withStages(next: RawStage[]): Pipeline {
    return { ...(pipeline.value ?? {}), stages: next };
  }

  /** A unique ID for a new stage of `type`. */
  function freshId(type: string): string {
    const base = BASE_ID[type] ?? "stage";
    const taken = new Set(rawStages(pipeline.value).map((s) => s.id));
    if (!taken.has(base)) return base;
    let n = 2;
    while (taken.has(`${base}-${n}`)) n++;
    return `${base}-${n}`;
  }

  /** Adds a stage of `type` after `after` (or first), beside it in the graph; its ID. */
  function addStage(type: string, after: string | null): string {
    const id = freshId(type);
    const list = rawStages(pipeline.value);
    const stage: RawStage = { id, type };
    if (after && byId.value.has(after)) stage.depends_on = [after];
    const at = after ? list.findIndex((s) => s.id === after) : -1;
    const next = [...list];
    next.splice(at >= 0 ? at + 1 : next.length, 0, stage);
    // Beside the stage it follows, below its other dependents; else below everything.
    const from = after ? positions.value[after] : undefined;
    let place: Point;
    if (from) {
      const siblings = stages.value.filter((s) => s.dependsOn.includes(after!)).length;
      place = { x: from.x + NODE_WIDTH + 72, y: from.y + siblings * (NODE_HEIGHT + 32) };
    } else {
      const bottom = Math.max(0, ...Object.values(positions.value).map((p) => p.y + NODE_HEIGHT + 32));
      place = { x: 0, y: Object.keys(positions.value).length ? bottom : 0 };
    }
    commit({ code: "added", id }, withStages(next), { ...positions.value, [id]: place }, id);
    return id;
  }

  /**
   * The stages that deploy environment `env` (E27-01, owner decision 2026-12-29): a deployment
   * stage after the build, named after the environment; for production, an approval gate first,
   * after the staging deployment when there is one. One undo step. Null when a stage already
   * deploys `env`, or no stage builds a release.
   */
  function addEnvironmentStages(env: string, kind: string): string[] | null {
    const list = rawStages(pipeline.value);
    if (list.some((s) => s.type === "deployment" && (s as Record<string, unknown>).environment === env)) return null;
    const build = [...list].reverse().find((s) => s.type === "image_build" || s.type === "static_build");
    if (!build) return null;
    const taken = new Set(list.map((s) => String(s.id)));
    const unique = (want: string) => {
      if (!taken.has(want)) return want;
      let n = 2;
      while (taken.has(`${want}-${n}`)) n++;
      return `${want}-${n}`;
    };
    const next = [...list];
    const added: string[] = [];
    let after = String(build.id);
    const place: Positions = { ...positions.value };
    const right = (from: string): Point => {
      const p = place[from] ?? { x: 0, y: 0 };
      return { x: p.x + NODE_WIDTH + 72, y: p.y };
    };
    if (kind === "production") {
      const staging = list.find(
        (s) => s.type === "deployment" && (s as Record<string, unknown>).environment === "staging",
      );
      if (staging) after = String(staging.id);
      const gate = unique(`approve-${env}`);
      taken.add(gate);
      next.push({ id: gate, type: "manual_approval", depends_on: [after] } as RawStage);
      place[gate] = right(after);
      added.push(gate);
      after = gate;
    }
    const id = unique(taken.has(env) ? `deploy-${env}` : env);
    const deploy: RawStage = { id, type: "deployment", depends_on: [after] };
    (deploy as Record<string, unknown>).environment = env;
    next.push(deploy);
    place[id] = right(after);
    added.push(id);
    commit({ code: "added", id }, withStages(next), place, id);
    return added;
  }

  /** Removes `id`, and it from every stage that depended on it. */
  function removeStage(id: string) {
    if (!byId.value.has(id)) return;
    const order = ordered.value.map((s) => s.id);
    const i = order.indexOf(id);
    const nextSelected = order[i + 1] ?? order[i - 1] ?? null;
    const next = rawStages(pipeline.value)
      .filter((s) => s.id !== id)
      .map((s) => (depsOf(s).includes(id) ? { ...s, depends_on: depsOf(s).filter((d) => d !== id) } : s));
    const { [id]: _gone, ...rest } = positions.value;
    void _gone;
    commit({ code: "deleted", name: byId.value.get(id)!.name }, withStages(next), rest, nextSelected);
  }

  /** Why `to` can't depend on `from`, or null when it can. */
  function cannotConnect(from: string, to: string): Message | null {
    if (!byId.value.has(from) || !byId.value.has(to)) return { code: "no_stage" };
    if (from === to) return { code: "self" };
    if (byId.value.get(to)!.dependsOn.includes(from)) return { code: "duplicate", from, to };
    // A cycle: `from` already runs after `to`, directly or not.
    const seen = new Set<string>();
    const stack = [from];
    while (stack.length) {
      const s = stack.pop()!;
      if (s === to) return { code: "loop", from, to };
      if (seen.has(s)) continue;
      seen.add(s);
      stack.push(...(byId.value.get(s)?.dependsOn ?? []));
    }
    return null;
  }

  /** Makes `to` run after `from`; why not, when it can't. */
  function connect(from: string, to: string): Message | null {
    const why = cannotConnect(from, to);
    if (why) {
      say(why);
      return why;
    }
    const next = rawStages(pipeline.value).map((s) => (s.id === to ? { ...s, depends_on: [...depsOf(s), from] } : s));
    commit({ code: "connected", from, to }, withStages(next));
    return null;
  }

  function disconnect(from: string, to: string) {
    if (!byId.value.get(to)?.dependsOn.includes(from)) return;
    const next = rawStages(pipeline.value).map((s) => {
      if (s.id !== to) return s;
      const deps = depsOf(s).filter((d) => d !== from);
      const { depends_on: _old, ...rest } = s;
      void _old;
      return deps.length ? { ...rest, depends_on: deps } : rest;
    });
    commit({ code: "disconnected", from, to }, withStages(next));
  }

  /** Sets (or, when empty, removes) the field at `path` of stage `id`: one undo step. */
  function setField(id: string, path: string[], value: unknown) {
    const list = rawStages(pipeline.value);
    const i = list.findIndex((s) => s.id === id);
    if (i < 0 || !path.length || path[0] === "id" || path[0] === "type") return;
    const updated = setIn(list[i]!, path, value);
    if (JSON.stringify(updated) === JSON.stringify(list[i])) return;
    const next = [...list];
    next[i] = updated;
    commit({ code: "changed", id, field: path.join(".") }, withStages(next));
  }

  /** Sets (or, when empty, removes) a pipeline-level field at `path` (name, concurrency,
   * defaults, triggers, secrets; never stages): one undo step. */
  function setPipelineField(path: string[], value: unknown) {
    if (!path.length || path[0] === "stages" || path[0] === "schema_version") return;
    const current = pipeline.value ?? {};
    const next = setIn(current, path, value);
    if (JSON.stringify(next) === JSON.stringify(current)) return;
    commit({ code: "changedPipeline", field: path.join(".") }, next);
  }

  /** Renames `from` to `to`, and every reference to it (depends_on, release_from). */
  function renameStage(from: string, to: string): Message | null {
    if (from === to) return null;
    if (!ID_PATTERN.test(to)) {
      say({ code: "bad_id", id: to });
      return { code: "bad_id", id: to };
    }
    const list = rawStages(pipeline.value);
    if (list.some((s) => s.id === to)) {
      say({ code: "id_taken", id: to });
      return { code: "id_taken", id: to };
    }
    const next = list.map((s) => {
      let out: RawStage = s.id === from ? { ...s, id: to } : s;
      if (depsOf(out).includes(from)) out = { ...out, depends_on: depsOf(out).map((d) => (d === from ? to : d)) };
      if (out.release_from === from) out = { ...out, release_from: to };
      return out;
    });
    const { [from]: at, ...rest } = positions.value;
    const nextPositions = at ? { ...rest, [to]: at } : rest;
    commit({ code: "renamed", from, to }, withStages(next), nextPositions, selected.value === from ? to : selected.value);
    return null;
  }

  /** Changes stage `id` to `type`, keeping the fields that type has; the dropped ones. */
  function changeType(id: string, type: string): string[] {
    const list = rawStages(pipeline.value);
    const i = list.findIndex((s) => s.id === id);
    const allowed = FIELDS[type];
    if (i < 0 || !allowed || list[i]!.type === type) return [];
    const kept: RawStage = { id, type };
    const dropped: string[] = [];
    for (const [k, v] of Object.entries(list[i]!)) {
      if (k === "id" || k === "type") continue;
      if (allowed.includes(k)) kept[k] = v;
      else dropped.push(k);
    }
    const next = [...list];
    next[i] = kept;
    commit({ code: "retyped", id, type, dropped }, withStages(next));
    return dropped;
  }

  /** Applies an engine fix for finding `rule`: one undo step; false when it no longer fits. */
  function applyFix(fix: Fix, rule: string): boolean {
    const next = applyTo(pipeline.value, fix);
    if (!next || typeof next !== "object") return false;
    commit({ code: "fixed", rule }, next as Pipeline);
    return true;
  }

  function undo() {
    const last = past.value.at(-1);
    if (!last) return;
    past.value = past.value.slice(0, -1);
    future.value = [...future.value, snapshot(last.label)];
    pipeline.value = last.pipeline;
    positions.value = last.positions;
    selected.value = last.selected;
    say({ code: "undone", what: last.label });
  }

  function redo() {
    const next = future.value.at(-1);
    if (!next) return;
    future.value = future.value.slice(0, -1);
    past.value = [...past.value, snapshot(next.label)];
    pipeline.value = next.pipeline;
    positions.value = next.positions;
    selected.value = next.selected;
    say({ code: "redone", what: next.label });
  }

  // ---- Navigation ----

  /** Where `id` is: its layer and its place in it. */
  function place(id: string): [number, number] {
    for (let l = 0; l < layers.value.length; l++) {
      const i = layers.value[l]!.indexOf(id);
      if (i >= 0) return [l, i];
    }
    return [-1, -1];
  }

  /**
   * Arrow keys (layer-aware, as in the spike): left and right move to the previous or next
   * layer, preferring a dependency or a dependent; up and down move within the layer. With
   * nothing selected, any arrow selects the first stage.
   */
  function navigate(dir: Direction) {
    const first = layers.value[0]?.[0];
    if (!selected.value) {
      if (first) select(first);
      return;
    }
    const cur = selected.value;
    const [l, i] = place(cur);
    if (l < 0) return;
    const layer = layers.value[l]!;
    if (dir === "up" || dir === "down") {
      const j = i + (dir === "down" ? 1 : -1);
      if (j >= 0 && j < layer.length) select(layer[j]!);
      return;
    }
    const target = layers.value[l + (dir === "right" ? 1 : -1)];
    if (!target) return;
    const related =
      dir === "right"
        ? target.find((id) => byId.value.get(id)?.dependsOn.includes(cur))
        : target.find((id) => byId.value.get(cur)?.dependsOn.includes(id));
    select(related ?? target[Math.min(i, target.length - 1)]!);
  }

  return {
    pipeline, stages, positions, selected, announcement, layers, edges, ordered, byId,
    loaded, dirty, layoutDirty, canUndo, canRedo, markSaved, baseValue,
    load, sameBase, tidy, move, select, navigate,
    addStage, addEnvironmentStages, removeStage, cannotConnect, connect, disconnect, setField, setPipelineField, renameStage, changeType, applyFix, undo, redo,
  };
}

export type PipelineModel = ReturnType<typeof usePipelineModel>;

/** Each project's draft, kept while the app runs (owner decision 2026-12-18). */
/**
 * Whether the graph may draw `c`. Vue Flow asks this of a connection being dragged, and also of
 * every edge it's given, which already exists and would count as a duplicate: those carry an
 * `id`, a dragged connection doesn't.
 */
export function mayConnect(model: PipelineModel, c: { source: string; target: string; id?: string }): boolean {
  return Boolean(c.id) || !model.cannotConnect(c.source, c.target);
}

const drafts = new Map<string, PipelineModel>();

export function draftFor(projectId: string): PipelineModel {
  let m = drafts.get(projectId);
  if (!m) {
    m = usePipelineModel();
    drafts.set(projectId, m);
  }
  return m;
}

/** Forgets every draft (tests). */
export function forgetDrafts() {
  drafts.clear();
}
