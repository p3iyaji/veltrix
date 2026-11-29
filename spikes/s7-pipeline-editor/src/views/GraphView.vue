<script setup lang="ts">
// The ONLY file that imports Vue Flow (@xyflow/vue 2; ported from the archived @vue-flow/core 1.x). Replacing the graph library means rewriting this file;
// the model, keyboard handling, list view and inspector are untouched (UX §12.3, ADR-003).
import { computed } from "vue";
import { Background, Position, VueFlow, type Connection, type NodeDragEvent } from "@xyflow/vue";
import "@xyflow/vue/dist/style.css";
import type { Editor } from "../editor/model";
import { autoLayout } from "../editor/layout";

const props = defineProps<{ editor: Editor }>();
const ed = props.editor;

// Full auto-layout runs once (no layout file); afterwards existing nodes keep their place and a
// new stage is placed beside the stage it follows, so an edit never triggers a full relayout.
if (Object.keys(ed.state.positions).length === 0) {
  Object.assign(ed.state.positions, autoLayout(ed.state.pipeline, {}));
}
const positions = computed(() => {
  const pos = ed.state.positions;
  for (const s of ed.state.pipeline.stages) {
    if (pos[s.id]) continue;
    const parent = s.depends_on?.[0] ? pos[s.depends_on[0]] : undefined;
    const siblings = s.depends_on?.[0] ? (ed.dependents.value.get(s.depends_on[0])?.length ?? 1) : 1;
    pos[s.id] = parent ? { x: parent.x + 244, y: parent.y + (siblings - 1) * 72 } : { x: 0, y: 0 };
  }
  return pos;
});
const nodes = computed(() =>
  ed.state.pipeline.stages.map((s) => ({
    id: s.id,
    position: positions.value[s.id]!,
    // v2 (like React Flow 12): the default node renders data.label; `data` is required.
    data: { label: `${s.id}\n${s.type}` },
    class: s.id === ed.state.selected ? "stage selected" : "stage",
    // Left-to-right layout: connect on the sides, not top/bottom (Vue Flow default).
    sourcePosition: Position.Right,
    targetPosition: Position.Left,
  })),
);
const edges = computed(() =>
  ed.state.pipeline.stages.flatMap((s) =>
    (s.depends_on ?? []).map((d) => ({ id: `${d}->${s.id}`, source: d, target: s.id })),
  ),
);

function onConnect(c: Connection) {
  const r = ed.connect(c.source, c.target);
  if (!r.ok) ed.state.announcement = `Can't connect: ${r.reason}`;
}
function onDragStop(e: NodeDragEvent) {
  ed.setPosition(e.node.id, e.node.position.x, e.node.position.y);
}
</script>

<template>
  <VueFlow
    class="graph"
    :nodes="nodes"
    :edges="edges"
    :delete-key-code="null"
    :disable-keyboard-a11y="true"
    :nodes-focusable="false"
    :edges-focusable="false"
    :min-zoom="0.2"
    :only-render-visible-elements="ed.state.pipeline.stages.length > 100"
    fit-view-on-init
    @node-click="(e) => ed.select(e.node.id)"
    @node-double-click="(e) => { ed.select(e.node.id); ed.openInspector(); }"
    @connect="onConnect"
    @node-drag-stop="onDragStop"
  >
    <Background />
  </VueFlow>
</template>

<style>
.graph { width: 100%; height: 100%; }
.vue-flow__node.stage { white-space: pre-line; font: 12px system-ui; width: 180px; }
.vue-flow__node.stage.selected { outline: 3px solid #2563eb; outline-offset: 2px; }
</style>
