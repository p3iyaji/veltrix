<script setup lang="ts">
// One text value (E21-03): saved when it changes (blur or Enter), so each change is one undo
// step; an empty value leaves the field out of the file.
import FieldProblems from "./FieldProblems.vue";

const props = defineProps<{
  id: string;
  label: string;
  help?: string;
  value: unknown;
  placeholder?: string;
  multiline?: boolean;
  monospace?: boolean;
  problems?: { severity: string; message: string; rule: string }[];
}>();
const emit = defineEmits<{ change: [value: string | undefined] }>();

function changed(e: Event) {
  const v = (e.target as HTMLInputElement | HTMLTextAreaElement).value.trim();
  emit("change", v === "" ? undefined : v);
}
const describedBy = () =>
  [props.help ? `${props.id}-help` : "", props.problems?.length ? `${props.id}-problems` : ""].filter(Boolean).join(" ") || undefined;
</script>

<template>
  <div
    class="flex flex-col gap-1"
    :data-field="id"
  >
    <label
      :for="id"
      class="text-sm font-medium"
    >{{ label }}</label>
    <textarea
      v-if="multiline"
      :id="id"
      :value="(value as string | undefined) ?? ''"
      :placeholder="placeholder"
      :aria-describedby="describedBy()"
      :aria-invalid="problems?.some((p) => p.severity === 'error') ? 'true' : undefined"
      rows="3"
      class="rounded border border-border bg-surface px-2 py-1 text-sm"
      :class="{ 'font-mono': monospace }"
      data-user-text
      @change="changed"
    />
    <input
      v-else
      :id="id"
      :value="(value as string | undefined) ?? ''"
      :placeholder="placeholder"
      :aria-describedby="describedBy()"
      :aria-invalid="problems?.some((p) => p.severity === 'error') ? 'true' : undefined"
      class="rounded border border-border bg-surface px-2 py-1 text-sm"
      :class="{ 'font-mono': monospace }"
      data-user-text
      @change="changed"
    >
    <p
      v-if="help"
      :id="`${id}-help`"
      class="text-xs text-fg-secondary"
    >
      {{ help }}
    </p>
    <FieldProblems
      :id="id"
      :problems="problems"
    />
  </div>
</template>
