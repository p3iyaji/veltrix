// The editor model: the only place that changes the pipeline. Views (graph, list) render it and
// send intents; none of them owns pipeline state. This is what makes Vue Flow replaceable (UX §12.3).
import { computed, reactive } from "vue";

export interface Stage {
  id: string;
  type: string;
  depends_on?: string[];
  [key: string]: unknown;
}

export interface Pipeline {
  schema_version: number;
  stages: Stage[];
  [key: string]: unknown;
}

export interface Positions {
  [stageId: string]: { x: number; y: number };
}

const HISTORY_LIMIT = 200;

export function createEditor(initial: Pipeline) {
  const state = reactive({
    pipeline: structuredClone(initial) as Pipeline,
    selected: (initial.stages[0]?.id ?? null) as string | null,
    inspectorOpen: false,
    // Editor-only node positions (ui/pipeline.layout.json); never part of the configuration.
    positions: {} as Positions,
    announcement: "",
  });
  const past: string[] = [];
  const future: string[] = [];

  const byId = computed(() => new Map(state.pipeline.stages.map((s) => [s.id, s])));
  const dependents = computed(() => {
    const m = new Map<string, string[]>();
    for (const s of state.pipeline.stages) {
      for (const d of s.depends_on ?? []) m.set(d, [...(m.get(d) ?? []), s.id]);
    }
    return m;
  });
  // Longest-path layer of each stage: 0 for roots. Used by list order and keyboard navigation.
  const layers = computed(() => {
    const layer = new Map<string, number>();
    const visit = (id: string, seen: Set<string>): number => {
      if (layer.has(id)) return layer.get(id)!;
      if (seen.has(id)) return 0; // cycle guard; cycles are rejected on edit
      seen.add(id);
      const deps = byId.value.get(id)?.depends_on ?? [];
      const l = deps.length ? Math.max(...deps.map((d) => visit(d, seen) + 1)) : 0;
      layer.set(id, l);
      return l;
    };
    for (const s of state.pipeline.stages) visit(s.id, new Set());
    return layer;
  });
  const ordered = computed(() =>
    [...state.pipeline.stages].sort(
      (a, b) => layers.value.get(a.id)! - layers.value.get(b.id)! || a.id.localeCompare(b.id),
    ),
  );

  function snapshot() {
    past.push(JSON.stringify(state.pipeline));
    if (past.length > HISTORY_LIMIT) past.shift();
    future.length = 0;
  }
  function announce(text: string) {
    state.announcement = text;
  }

  function reachable(from: string, to: string): boolean {
    // true if `to` can be reached from `from` by following dependents
    const stack = [from];
    const seen = new Set<string>();
    while (stack.length) {
      const id = stack.pop()!;
      if (id === to) return true;
      if (seen.has(id)) continue;
      seen.add(id);
      stack.push(...(dependents.value.get(id) ?? []));
    }
    return false;
  }

  return {
    state,
    layers,
    ordered,
    dependents,
    byId,
    select(id: string | null) {
      state.selected = id;
    },
    openInspector() {
      if (state.selected) state.inspectorOpen = true;
    },
    closeInspector() {
      state.inspectorOpen = false;
    },
    addDependent(parent: string | null = state.selected) {
      snapshot();
      let n = state.pipeline.stages.length + 1;
      while (byId.value.has(`stage-${n}`)) n++;
      const id = `stage-${n}`;
      state.pipeline.stages.push({ id, type: "test", depends_on: parent ? [parent] : [], commands: [] });
      state.selected = id;
      announce(`Added ${id}${parent ? ` after ${parent}` : ""}`);
      return id;
    },
    remove(id: string | null = state.selected) {
      if (!id) return;
      snapshot();
      const lost = dependents.value.get(id) ?? [];
      state.pipeline.stages = state.pipeline.stages
        .filter((s) => s.id !== id)
        .map((s) => (s.depends_on?.includes(id) ? { ...s, depends_on: s.depends_on.filter((d) => d !== id) } : s));
      delete state.positions[id];
      state.selected = lost[0] ?? ordered.value[0]?.id ?? null;
      announce(`Removed ${id}. Undo with Ctrl or Command Z`);
    },
    /** Make `target` depend on `source`. Rejects self-links, duplicates and cycles. */
    connect(source: string, target: string): { ok: boolean; reason?: string } {
      const t = byId.value.get(target);
      if (!t || !byId.value.has(source)) return { ok: false, reason: "unknown stage" };
      if (source === target) return { ok: false, reason: "a stage can't depend on itself" };
      if (t.depends_on?.includes(source)) return { ok: false, reason: "already connected" };
      if (reachable(target, source)) return { ok: false, reason: `would create a cycle (${source} already follows ${target})` };
      snapshot();
      t.depends_on = [...(t.depends_on ?? []), source];
      announce(`${target} now runs after ${source}`);
      return { ok: true };
    },
    disconnect(source: string, target: string) {
      const t = byId.value.get(target);
      if (!t?.depends_on?.includes(source)) return;
      snapshot();
      t.depends_on = t.depends_on.filter((d) => d !== source);
      announce(`${target} no longer waits for ${source}`);
    },
    setPosition(id: string, x: number, y: number) {
      state.positions[id] = { x, y }; // layout only: not undoable configuration
    },
    undo() {
      const prev = past.pop();
      if (!prev) return;
      future.push(JSON.stringify(state.pipeline));
      state.pipeline = JSON.parse(prev);
      if (state.selected && !byId.value.has(state.selected)) state.selected = ordered.value[0]?.id ?? null;
      announce("Undone");
    },
    redo() {
      const next = future.pop();
      if (!next) return;
      past.push(JSON.stringify(state.pipeline));
      state.pipeline = JSON.parse(next);
      announce("Redone");
    },
    /** Keyboard navigation over the DAG: left/right = dependency/dependent, up/down = same layer. */
    neighbour(dir: "left" | "right" | "up" | "down"): string | null {
      const cur = state.selected;
      if (!cur) return ordered.value[0]?.id ?? null;
      if (dir === "left") return byId.value.get(cur)?.depends_on?.[0] ?? null;
      if (dir === "right") return dependents.value.get(cur)?.[0] ?? null;
      const layer = layers.value.get(cur);
      const same = ordered.value.filter((s) => layers.value.get(s.id) === layer);
      const i = same.findIndex((s) => s.id === cur);
      return same[dir === "up" ? i - 1 : i + 1]?.id ?? null;
    },
    toJSON(): string {
      return JSON.stringify(state.pipeline, null, 2);
    },
  };
}

export type Editor = ReturnType<typeof createEditor>;

/** A synthetic pipeline of `n` stages in layers of up to 5, each depending on 1-2 earlier stages. */
export function generatePipeline(n: number): Pipeline {
  const stages: Stage[] = [];
  const types = ["dependency_install", "test", "static_analysis", "image_build", "deployment"];
  for (let i = 0; i < n; i++) {
    const layer = Math.floor(i / 5);
    const prev = stages.filter((_, j) => Math.floor(j / 5) === layer - 1);
    const deps = prev.length ? [prev[i % prev.length]!.id, prev[(i + 2) % prev.length]!.id] : [];
    stages.push({ id: `s${String(i + 1).padStart(3, "0")}`, type: types[layer % types.length]!, depends_on: [...new Set(deps)] });
  }
  return { schema_version: 1, name: `generated-${n}`, stages };
}
