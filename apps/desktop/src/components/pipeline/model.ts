// The pipeline editor's model (UX §12.3; spike S7; E21-01, owner decisions 2026-12-18): the
// only owner of the pipeline being shown, its stages' DAG layers, the selection and keyboard
// navigation, and node positions. It knows nothing of Vue Flow, so the graph library can be
// replaced (ADR-003). Editing (add, connect, delete, undo) comes with E21-02.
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

/** The editor's state for one pipeline. */
export function usePipelineModel() {
  const stages = shallowRef<Stage[]>([]);
  const positions = ref<Positions>({});
  const selected = ref<string | null>(null);
  /** The last thing to announce (a live region reads it). */
  const announcement = ref("");

  const layers = computed(() => layersOf(stages.value));
  const byId = computed(() => new Map(stages.value.map((s) => [s.id, s])));
  const edges = computed(() =>
    stages.value.flatMap((s) => s.dependsOn.map((d) => ({ id: `${d}->${s.id}`, source: d, target: s.id }))),
  );
  /** Stages in run order: layer by layer. */
  const ordered = computed(() => layers.value.flat().map((id) => byId.value.get(id)!).filter(Boolean));

  function load(pipeline: unknown, layout: Positions | null, autoLayout: (s: Stage[]) => Positions) {
    stages.value = stagesOf(pipeline);
    const known = layout && stages.value.every((s) => layout[s.id]) ? layout : null;
    // Layout once: the file's positions, else an automatic layout (Config Spec §8.3).
    positions.value = known ? { ...known } : autoLayout(stages.value);
    if (selected.value && !byId.value.has(selected.value)) selected.value = null;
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
    if (s) announcement.value = s.name;
  }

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

  return { stages, positions, selected, announcement, layers, edges, ordered, byId, load, tidy, move, select, navigate };
}

export type PipelineModel = ReturnType<typeof usePipelineModel>;
