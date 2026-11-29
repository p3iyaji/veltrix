<script setup lang="ts">
import { computed, ref } from "vue";
import { createEditor, generatePipeline, type Pipeline } from "./editor/model";
import { onEditorKey } from "./editor/keyboard";
import GraphView from "./views/GraphView.vue";
import ListView from "./views/ListView.vue";
import laravel from "./laravel-pipeline.json";

const params = new URLSearchParams(location.search);
const n = Number(params.get("stages") ?? 0);
const editor = createEditor(n > 0 ? generatePipeline(n) : (laravel as unknown as Pipeline));
const view = ref<"graph" | "list">(params.get("view") === "list" ? "list" : "graph");
const selectedStage = computed(() => (editor.state.selected ? editor.byId.value.get(editor.state.selected) : undefined));
// Exposed for the benchmark and for checking that both views edit the same model.
(window as unknown as { __editor: typeof editor }).__editor = editor;
</script>

<template>
  <header>
    <strong>Pipeline: {{ editor.state.pipeline.name ?? "pipeline" }}</strong>
    <span>{{ editor.state.pipeline.stages.length }} stages</span>
    <fieldset role="radiogroup" aria-label="View">
      <label><input v-model="view" type="radio" value="graph" /> Graph</label>
      <label><input v-model="view" type="radio" value="list" /> List</label>
    </fieldset>
    <span class="hint">Arrows move · Enter inspect · A add after · Delete remove · Ctrl/Cmd+Z undo</span>
  </header>
  <main id="editor" tabindex="0" aria-label="Pipeline editor" @keydown="onEditorKey(editor, $event)">
    <GraphView v-if="view === 'graph'" :editor="editor" />
    <ListView v-else :editor="editor" />
    <aside v-if="editor.state.inspectorOpen && selectedStage" class="inspector" aria-label="Stage inspector">
      <h2>{{ selectedStage.id }}</h2>
      <pre>{{ JSON.stringify(selectedStage, null, 2) }}</pre>
      <button type="button" @click="editor.closeInspector()">Close (Esc)</button>
    </aside>
  </main>
  <div aria-live="polite" class="sr-only">{{ editor.state.announcement }}</div>
</template>

<style>
html, body, #app { margin: 0; height: 100%; }
#app { display: flex; flex-direction: column; font: 13px system-ui; }
header { display: flex; gap: 16px; align-items: center; padding: 8px 12px; border-bottom: 1px solid #ddd; }
header fieldset { border: 0; display: flex; gap: 8px; padding: 0; margin: 0; }
.hint { color: #555; }
main { flex: 1; position: relative; min-height: 0; }
main:focus-visible { outline: 3px solid #2563eb; outline-offset: -3px; }
.inspector { position: absolute; right: 0; top: 0; bottom: 0; width: 320px; background: #fff; border-left: 1px solid #ddd; padding: 12px; overflow: auto; }
.sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
</style>
