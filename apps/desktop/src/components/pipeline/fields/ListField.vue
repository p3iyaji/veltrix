<script setup lang="ts">
// A list of strings as rows (E21-03): each row an input with a remove button, and Add. A row
// is saved when it changes (blur or Enter), so each change is one undo step.
import { nextTick, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import FieldProblems from "./FieldProblems.vue";

const props = defineProps<{
  id: string;
  label: string;
  help?: string;
  items: string[];
  placeholder?: string;
  monospace?: boolean;
  problems?: { severity: string; message: string; rule: string }[];
}>();
const emit = defineEmits<{ change: [items: string[]] }>();
const { t } = useI18n();
const newRow = ref<HTMLInputElement>();

function set(i: number, value: string) {
  const next = [...props.items];
  next[i] = value;
  emit("change", next.filter((v) => v.trim() !== ""));
}

function remove(i: number) {
  emit("change", props.items.filter((_, j) => j !== i));
}

/** A new, empty row: saved once something is typed in it. */
const adding = ref(false);
async function add() {
  adding.value = true;
  await nextTick();
  newRow.value?.focus();
}
function addValue(value: string) {
  adding.value = false;
  if (value.trim()) emit("change", [...props.items, value.trim()]);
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
      :id="`${id}-help`"
      class="text-xs text-fg-secondary"
    >
      {{ help }}
    </p>
    <div
      v-for="(item, i) in items"
      :key="`${i}-${item}`"
      class="flex gap-1"
    >
      <input
        :value="item"
        :aria-label="t('pipeline.fields.row', { label, n: i + 1 })"
        :aria-describedby="help ? `${id}-help` : undefined"
        class="min-w-0 flex-1 rounded border border-border bg-surface px-2 py-1 text-sm"
        :class="{ 'font-mono': monospace }"
        data-user-text
        @change="set(i, ($event.target as HTMLInputElement).value)"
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
      :aria-label="t('pipeline.fields.row', { label, n: items.length + 1 })"
      :placeholder="placeholder"
      class="rounded border border-border bg-surface px-2 py-1 text-sm"
      :class="{ 'font-mono': monospace }"
      data-user-text
      data-new-row
      @change="addValue(($event.target as HTMLInputElement).value)"
      @blur="adding = false"
    >
    <Button
      v-else
      variant="outline"
      size="sm"
      class="self-start"
      :aria-label="t('pipeline.fields.addRow', { label })"
      data-action="add-row"
      @click="add"
    >
      {{ t("pipeline.fields.add") }}
    </Button>
    <FieldProblems
      :id="id"
      :problems="problems"
    />
  </fieldset>
</template>
