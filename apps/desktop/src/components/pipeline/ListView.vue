<script setup lang="ts">
// The pipeline as a list, in run order (UX §12.3; NFR-19; E21-01): the same model as the graph,
// with the same selection and keys. It's the default above 100 stages. Editing in the list
// comes with E21-02.
import { useI18n } from "vue-i18n";
import type { PipelineModel } from "./model";

defineProps<{ model: PipelineModel; typeLabel: (type: string) => string }>();
const emit = defineEmits<{ inspect: [id: string] }>();
const { t } = useI18n();
</script>

<template>
  <ol
    class="flex flex-col gap-3"
    data-view="list"
  >
    <li
      v-for="(layer, i) in model.layers.value"
      :key="i"
    >
      <h2 class="mb-1 text-xs font-medium uppercase text-fg-secondary">
        {{ t("pipeline.list.step", { n: i + 1 }) }}
      </h2>
      <ul class="flex flex-col gap-1">
        <li
          v-for="id in layer"
          :key="id"
        >
          <button
            type="button"
            tabindex="-1"
            class="flex w-full items-baseline gap-3 rounded-md border px-3 py-2 text-left"
            :class="model.selected.value === id ? 'border-accent ring-2 ring-accent' : 'border-border'"
            :data-row="id"
            :data-selected="model.selected.value === id ? 'true' : undefined"
            :aria-current="model.selected.value === id ? 'true' : undefined"
            @click="model.select(id)"
            @dblclick="emit('inspect', id)"
          >
            <span class="text-sm font-medium">{{ model.byId.value.get(id)?.name }}</span>
            <span class="text-xs text-fg-secondary">{{ typeLabel(model.byId.value.get(id)?.type ?? "") }}</span>
            <span
              v-if="model.byId.value.get(id)?.dependsOn.length"
              class="ml-auto text-xs text-fg-secondary"
            >
              {{ t("pipeline.list.after", { stages: model.byId.value.get(id)!.dependsOn.map((d) => model.byId.value.get(d)?.name ?? d).join(", ") }) }}
            </span>
          </button>
        </li>
      </ul>
    </li>
  </ol>
</template>
