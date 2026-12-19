<script setup lang="ts">
// Names and values (environment variables) as rows (E21-03): a name and a value per row,
// with remove and Add. Saved when a row changes, so each change is one undo step.
import { computed, nextTick, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import FieldProblems from "./FieldProblems.vue";

const props = defineProps<{ id: string; label: string; help?: string; value: Record<string, unknown> | undefined; problems?: { severity: string; message: string; rule: string }[] }>();
const emit = defineEmits<{ change: [value: Record<string, string>] }>();
const { t } = useI18n();

const entries = computed(() => Object.entries(props.value ?? {}).map(([k, v]) => [k, String(v)] as [string, string]));
const adding = ref(false);
const newRow = ref<HTMLInputElement>();
async function startAdd() {
  adding.value = true;
  await nextTick();
  newRow.value?.focus();
}

function emitFrom(list: [string, string][]) {
  emit("change", Object.fromEntries(list.filter(([k]) => k.trim() !== "")));
}
function setKey(i: number, key: string) {
  const list = entries.value.map((e) => [...e] as [string, string]);
  list[i]![0] = key.trim();
  emitFrom(list);
}
function setValue(i: number, value: string) {
  const list = entries.value.map((e) => [...e] as [string, string]);
  list[i]![1] = value;
  emitFrom(list);
}
function remove(i: number) {
  emitFrom(entries.value.filter((_, j) => j !== i));
}
function addKey(key: string) {
  adding.value = false;
  if (key.trim()) emitFrom([...entries.value, [key.trim(), ""]]);
}
</script>

<template>
  <fieldset
    class="flex flex-col gap-1"
    :data-field="id"
  >
    <legend class="text-sm font-medium">
      {{ label }}
    </legend>
    <p
      v-if="help"
      class="text-xs text-fg-secondary"
    >
      {{ help }}
    </p>
    <div
      v-for="([k, v], i) in entries"
      :key="k"
      class="flex gap-1"
    >
      <input
        :value="k"
        :aria-label="t('pipeline.fields.name', { label, n: i + 1 })"
        class="w-2/5 min-w-0 rounded border border-border bg-surface px-2 py-1 font-mono text-sm"
        data-user-text
        @change="setKey(i, ($event.target as HTMLInputElement).value)"
      >
      <input
        :value="v"
        :aria-label="t('pipeline.fields.value', { label, name: k })"
        class="min-w-0 flex-1 rounded border border-border bg-surface px-2 py-1 font-mono text-sm"
        data-user-text
        @change="setValue(i, ($event.target as HTMLInputElement).value)"
      >
      <Button
        variant="ghost"
        size="sm"
        :aria-label="t('pipeline.fields.removeRow', { label, n: i + 1 })"
        data-action="remove-row"
        @click="remove(i)"
      >
        ×
      </Button>
    </div>
    <input
      v-if="adding"
      ref="newRow"
      :aria-label="t('pipeline.fields.name', { label, n: entries.length + 1 })"
      class="rounded border border-border bg-surface px-2 py-1 font-mono text-sm"
      data-user-text
      data-new-row
      @change="addKey(($event.target as HTMLInputElement).value)"
      @blur="adding = false"
    >
    <Button
      v-else
      variant="outline"
      size="sm"
      class="self-start"
      :aria-label="t('pipeline.fields.addRow', { label })"
      data-action="add-row"
      @click="startAdd"
    >
      {{ t("pipeline.fields.add") }}
    </Button>
    <FieldProblems
      :id="id"
      :problems="problems"
    />
  </fieldset>
</template>
