<script setup lang="ts">
// The pipeline's graph (UX §12.3; spike S7; E21-01, E21-02). The only file that imports Vue
// Flow (`@xyflow/vue`), so it can be replaced (ADR-003): it renders the model and sends it
// intents (select, move, connect). Vue Flow's own keyboard handling and deletion are off; the
// editor's one key handler drives both views. Dragging from a stage's right handle to another's
// left makes it run after the first; the model refuses self-links, duplicates and loops (the
// list and the details panel do the same by keyboard). The view pans to a stage selected off
// screen, fit-to-view never zooms below a readable minimum, and larger pipelines get a minimap.
// The small attribution link stays, as the library asks (owner decision 2026-12-18).
import "@xyflow/vue/dist/style.css";
import { Handle, MiniMap, Position, VueFlow, type Connection, type Node, type VueFlowInstance } from "@xyflow/vue";
import { computed, ref, shallowRef, unref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { NODE_HEIGHT, NODE_WIDTH } from "./layout";
import { MINIMAP_FROM, mayConnect, type Message, type PipelineModel } from "./model";

/** A stage's state in a run, as the node shows it. */
type RunState = { label: string; status: string };

const props = defineProps<{
  model: PipelineModel;
  typeLabel: (type: string) => string;
  /** Findings per stage, for its badge. */
  issues?: Record<string, { errors: number; warnings: number }>;
  /** View only (a run's stages, E22-02): no dragging or connecting. */
  readonly?: boolean;
  /** Each stage's state in a run, in words and as a status, shown on the node. */
  states?: Record<string, { label: string; status: string }>;
}>();
const emit = defineEmits<{ inspect: [id: string]; refused: [why: Message] }>();

const canConnect = (c: { source: string; target: string; id?: string }) => mayConnect(props.model, c);
function connect(c: Connection) {
  const why = props.model.connect(c.source, c.target);
  if (why) emit("refused", why);
}
const { t } = useI18n();

/** Below this zoom, stage names stop being readable. */
const MIN_ZOOM = 0.6;

// Vue Flow writes its measurements onto the nodes it's given, so they're rebuilt only when the
// model's stages or positions change, never as a computed it would keep invalidating.
const nodes = shallowRef<Node[]>([]);
watch(
  [() => props.model.stages.value, () => props.model.positions.value, () => props.states],
  ([stages, positions, states]) => {
    nodes.value = stages.map((s) => ({
      id: s.id,
      type: "stage",
      position: { ...(positions[s.id] ?? { x: 0, y: 0 }) },
      // A run's state goes in the node's data: Vue Flow re-renders a node when its data changes.
      data: { name: s.name, type: s.type, state: states?.[s.id] },
      width: NODE_WIDTH,
      height: NODE_HEIGHT,
    }));
  },
  { immediate: true },
);
const edges = computed(() => props.model.edges.value.map((e) => ({ ...e, type: "smoothstep" })));

const flow = ref<VueFlowInstance>();
const box = ref<HTMLElement>();

function init(instance: VueFlowInstance) {
  flow.value = instance;
  void instance.fitView({ minZoom: MIN_ZOOM, padding: 0.1 });
}

// Pan to a stage selected off screen (by keyboard), keeping the zoom.
watch(
  () => props.model.selected.value,
  (id) => {
    const f = flow.value;
    const p = id ? props.model.positions.value[id] : undefined;
    if (!f || !p || !box.value) return;
    // Typed as a ref, but the instance unwraps it.
    const vp = unref(f.viewport);
    if (!vp) return;
    const { x, y, zoom } = vp;
    const left = p.x * zoom + x;
    const top = p.y * zoom + y;
    const w = box.value.clientWidth;
    const h = box.value.clientHeight;
    // Not laid out (hidden, or no layout at all): nothing to pan.
    if (!w || !h || !Number.isFinite(x) || !Number.isFinite(y) || !zoom) return;
    const inside = left >= 0 && top >= 0 && left + NODE_WIDTH * zoom <= w && top + NODE_HEIGHT * zoom <= h;
    if (!inside) void f.setCenter(p.x + NODE_WIDTH / 2, p.y + NODE_HEIGHT / 2, { zoom, duration: 200 });
  },
);

function fit() {
  void flow.value?.fitView({ minZoom: MIN_ZOOM, padding: 0.1, duration: 200 });
}
defineExpose({ fit });
</script>

<template>
  <div
    ref="box"
    class="h-full min-h-80 w-full"
    data-view="graph"
  >
    <VueFlow
      :nodes="nodes"
      :edges="edges"
      :min-zoom="MIN_ZOOM"
      :max-zoom="1.5"
      :nodes-connectable="!readonly"
      :nodes-draggable="!readonly"
      :is-valid-connection="canConnect"
      :nodes-focusable="false"
      :edges-focusable="false"
      :elements-selectable="false"
      :delete-key-code="null"
      :disable-keyboard-a11y="true"
      :aria-label-config="{ 'handle.ariaLabel': undefined }"
      @init="init"
      @node-click="({ node }) => model.select(node.id)"
      @node-double-click="({ node }) => emit('inspect', node.id)"
      @node-drag-stop="({ node }) => model.move(node.id, node.position)"
      @connect="connect"
    >
      <template #node-stage="{ id, data }">
        <div
          class="flex h-full w-full flex-col justify-center rounded-md border bg-surface-raised px-3 text-left"
          :class="model.selected.value === id ? 'border-accent ring-2 ring-accent' : 'border-border'"
          :data-node="id"
          :data-selected="model.selected.value === id ? 'true' : undefined"
        >
          <Handle
            aria-hidden="true"
            type="target"
            :position="Position.Left"
            :connectable="!readonly"
          />
          <span class="flex items-center gap-1">
            <span class="truncate text-sm font-medium">{{ data.name }}</span>
            <span
              v-if="issues?.[id]?.errors || issues?.[id]?.warnings"
              class="ml-auto shrink-0 rounded px-1 text-xs font-medium"
              :class="issues![id]!.errors ? 'bg-danger-bg text-danger' : 'bg-warning-bg text-warning'"
              :data-badge="id"
            >{{ issues![id]!.errors ? t("pipeline.badge.errors", { count: issues![id]!.errors }) : t("pipeline.badge.warnings", { count: issues![id]!.warnings }) }}</span>
          </span>
          <span
            v-if="data.state"
            class="truncate text-xs font-medium"
            :data-node-state="(data.state as RunState).status"
          >{{ (data.state as RunState).label }}</span>
          <span
            v-else
            class="truncate text-xs text-fg-secondary"
          >{{ typeLabel(String(data.type)) }}</span>
          <Handle
            aria-hidden="true"
            type="source"
            :position="Position.Right"
            :connectable="!readonly"
          />
        </div>
      </template>
      <MiniMap
        v-if="model.stages.value.length >= MINIMAP_FROM"
        pannable
        zoomable
        :aria-label="t('pipeline.minimap')"
      />
    </VueFlow>
  </div>
</template>
