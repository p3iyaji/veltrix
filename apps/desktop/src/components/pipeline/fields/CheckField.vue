<script setup lang="ts">
// A yes/no setting (E21-03): saved at once, one undo step.
import FieldProblems from "./FieldProblems.vue";

defineProps<{
  id: string;
  label: string;
  help?: string;
  checked: boolean;
  problems?: { severity: string; message: string; rule: string }[];
}>();
const emit = defineEmits<{ change: [checked: boolean] }>();
</script>

<template>
  <div
    class="flex flex-col gap-1"
    :data-field="id"
  >
    <label class="flex items-center gap-2 text-sm font-medium">
      <input
        :id="id"
        type="checkbox"
        :checked="checked"
        :aria-describedby="help ? `${id}-help` : undefined"
        @change="emit('change', ($event.target as HTMLInputElement).checked)"
      >
      {{ label }}
    </label>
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
