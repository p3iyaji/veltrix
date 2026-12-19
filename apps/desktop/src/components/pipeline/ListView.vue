<script setup lang="ts">
// The pipeline as a list, in run order (UX §12.3; NFR-19; E21-01, E21-02): a complete
// alternative to the graph, on the same model, with the same selection and keys. Each stage
// lists what it runs after, with a remove button for each, an Add dependency picker that's
// rendered only when opened (never one per row: spike S7), and Delete. It's the default above
// 100 stages.
import { computed, nextTick, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import type { Message, PipelineModel } from "./model";

const props = defineProps<{
  model: PipelineModel;
  typeLabel: (type: string) => string;
  /** Findings per stage, for its badge. */
  issues?: Record<string, { errors: number; warnings: number }>;
}>();
const emit = defineEmits<{ inspect: [id: string]; refused: [why: Message] }>();
const { t } = useI18n();

const nameOf = (id: string) => props.model.byId.value.get(id)?.name ?? id;

/** The stage whose Add dependency picker is open. */
const picking = ref<string | null>(null);
const pick = ref("");
const picker = ref<HTMLSelectElement[]>([]);

/** Stages `id` could run after: not itself, not already, no loop. */
const candidates = computed(() =>
  picking.value
    ? props.model.ordered.value.filter((s) => !props.model.cannotConnect(s.id, picking.value!))
    : [],
);

async function openPicker(id: string) {
  picking.value = id;
  pick.value = "";
  await nextTick();
  picker.value[0]?.focus();
}

function addDependency() {
  if (!picking.value || !pick.value) return;
  const why = props.model.connect(pick.value, picking.value);
  if (why) emit("refused", why);
  picking.value = null;
}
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
          class="flex flex-col gap-2 rounded-md border px-3 py-2"
          :class="model.selected.value === id ? 'border-accent ring-2 ring-accent' : 'border-border'"
          :data-row="id"
          :data-selected="model.selected.value === id ? 'true' : undefined"
          :aria-current="model.selected.value === id ? 'true' : undefined"
        >
          <div class="flex flex-wrap items-baseline gap-3">
            <button
              type="button"
              tabindex="-1"
              class="text-left text-sm font-medium"
              data-action="select"
              @click="model.select(id)"
              @dblclick="emit('inspect', id)"
            >
              {{ nameOf(id) }}
            </button>
            <span class="text-xs text-fg-secondary">{{ typeLabel(model.byId.value.get(id)?.type ?? "") }}</span>
            <span
              v-if="issues?.[id]?.errors || issues?.[id]?.warnings"
              class="shrink-0 rounded px-1 text-xs font-medium"
              :class="issues![id]!.errors ? 'bg-danger-bg text-danger' : 'bg-warning-bg text-warning'"
              :data-badge="id"
            >{{ issues![id]!.errors ? t("pipeline.badge.errors", { count: issues![id]!.errors }) : t("pipeline.badge.warnings", { count: issues![id]!.warnings }) }}</span>
            <Button
              variant="ghost"
              size="sm"
              class="ml-auto"
              :aria-label="t('pipeline.list.delete', { name: nameOf(id) })"
              data-action="delete"
              @click="model.removeStage(id)"
            >
              {{ t("pipeline.list.deleteShort") }}
            </Button>
          </div>
          <div class="flex flex-wrap items-center gap-2 text-xs">
            <span class="text-fg-secondary">
              {{ model.byId.value.get(id)?.dependsOn.length ? t("pipeline.list.afterLabel") : t("pipeline.inspector.first") }}
            </span>
            <span
              v-for="d in model.byId.value.get(id)?.dependsOn ?? []"
              :key="d"
              class="flex items-center gap-1 rounded border border-border px-1.5"
              :data-dependency="d"
            >
              {{ nameOf(d) }}
              <button
                type="button"
                class="px-1"
                :aria-label="t('pipeline.list.removeDependency', { stage: nameOf(id), dependency: nameOf(d) })"
                data-action="remove-dependency"
                @click="model.disconnect(d, id)"
              >×</button>
            </span>
            <template v-if="picking === id">
              <label
                class="sr-only"
                :for="`pick-${id}`"
              >{{ t("pipeline.list.pickLabel", { stage: nameOf(id) }) }}</label>
              <select
                :id="`pick-${id}`"
                ref="picker"
                v-model="pick"
                class="rounded border border-border bg-surface px-1 py-0.5"
                data-picker
                @keydown.stop.escape="picking = null"
                @keydown.stop.enter.prevent="addDependency"
              >
                <option
                  value=""
                  disabled
                >
                  {{ t("pipeline.list.pickPlaceholder") }}
                </option>
                <option
                  v-for="c in candidates"
                  :key="c.id"
                  :value="c.id"
                >
                  {{ c.name }}
                </option>
              </select>
              <Button
                size="sm"
                :disabled="!pick"
                data-action="confirm-dependency"
                @click="addDependency"
              >
                {{ t("pipeline.list.add") }}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                data-action="cancel-dependency"
                @click="picking = null"
              >
                {{ t("pipeline.list.cancel") }}
              </Button>
            </template>
            <Button
              v-else
              size="sm"
              variant="outline"
              :aria-label="t('pipeline.list.addDependencyTo', { stage: nameOf(id) })"
              data-action="add-dependency"
              @click="openPicker(id)"
            >
              {{ t("pipeline.list.addDependency") }}
            </Button>
          </div>
        </li>
      </ul>
    </li>
  </ol>
</template>
