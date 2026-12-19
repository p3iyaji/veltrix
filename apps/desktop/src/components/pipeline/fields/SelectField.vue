<script setup lang="ts">
// One choice (E21-03). The empty option, when there is one, leaves the field out of the file
// (its default applies).
import FieldProblems from "./FieldProblems.vue";

const props = defineProps<{
  id: string;
  label: string;
  help?: string;
  value: unknown;
  options: { value: string; label: string }[];
  /** The empty option's label (the default); none means a value is required. */
  empty?: string;
  problems?: { severity: string; message: string; rule: string }[];
}>();
const emit = defineEmits<{ change: [value: string | undefined] }>();

function changed(e: Event) {
  const v = (e.target as HTMLSelectElement).value;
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
    <select
      :id="id"
      :value="value === undefined || value === null ? '' : String(value)"
      :aria-describedby="describedBy()"
      class="rounded border border-border bg-surface px-2 py-1 text-sm"
      @change="changed"
    >
      <option
        v-if="empty !== undefined"
        value=""
      >
        {{ empty }}
      </option>
      <option
        v-for="o in options"
        :key="o.value"
        :value="o.value"
      >
        {{ o.label }}
      </option>
    </select>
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
