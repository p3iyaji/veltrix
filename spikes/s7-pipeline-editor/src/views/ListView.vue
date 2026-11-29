<script setup lang="ts">
// Complete, accessible alternative to the graph (UX §13.1): same model, same keyboard handler.
import { computed, ref } from "vue";
import type { Editor } from "../editor/model";

const props = defineProps<{ editor: Editor }>();
const ed = props.editor;
const ids = computed(() => ed.state.pipeline.stages.map((s) => s.id));
// The "add dependency" choices are rendered only for the row being edited (not N x N options).
const addingFor = ref<string | null>(null);

function addDep(target: string, ev: Event) {
  const sel = ev.target as HTMLSelectElement;
  if (!sel.value) return;
  const r = ed.connect(sel.value, target);
  if (!r.ok) ed.state.announcement = `Can't connect: ${r.reason}`;
  sel.value = "";
}
</script>

<template>
  <ol class="list" aria-label="Pipeline stages in run order">
    <li
      v-for="s in ed.ordered.value"
      :key="s.id"
      :class="{ selected: s.id === ed.state.selected }"
      :aria-current="s.id === ed.state.selected ? 'true' : undefined"
      @click="ed.select(s.id)"
    >
      <button type="button" class="name" @click="ed.select(s.id)" @dblclick="ed.openInspector()">
        {{ s.id }} <small>({{ s.type }}, step {{ (ed.layers.value.get(s.id) ?? 0) + 1 }})</small>
      </button>
      <span class="deps">
        after:
        <template v-if="s.depends_on?.length">
          <button v-for="d in s.depends_on" :key="d" type="button" class="dep"
                  :aria-label="`Remove dependency on ${d}`" @click.stop="ed.disconnect(d, s.id)">{{ d }} ✕</button>
        </template>
        <em v-else>start</em>
        <select v-if="addingFor === s.id" :aria-label="`Add a stage that ${s.id} runs after`"
                @change="addDep(s.id, $event); addingFor = null" @blur="addingFor = null" @keydown.stop>
          <option value="">choose…</option>
          <option v-for="o in ids.filter((x) => x !== s.id && !s.depends_on?.includes(x))" :key="o" :value="o">{{ o }}</option>
        </select>
        <button v-else type="button" :aria-label="`Add a stage that ${s.id} runs after`" @click.stop="addingFor = s.id">+ add</button>
      </span>
    </li>
  </ol>
</template>

<style>
.list { font: 13px system-ui; margin: 0; padding: 8px 8px 8px 32px; overflow: auto; height: 100%; box-sizing: border-box; }
.list li { padding: 4px 6px; border-radius: 4px; display: flex; gap: 12px; align-items: center; min-height: 28px; }
.list li.selected { outline: 3px solid #2563eb; }
.list .name { min-width: 220px; text-align: left; }
.list .dep { margin-right: 4px; }
</style>
