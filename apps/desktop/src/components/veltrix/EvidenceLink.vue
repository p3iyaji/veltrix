<script setup lang="ts">
// Where a finding comes from, as a "file:line" chip (UX §12.2). It asks its parent to open the
// file: VELTRIX's viewer, or the user's editor later (UX O4).
import { FileCode } from "@lucide/vue";
import { computed } from "vue";

const props = defineProps<{
  /** The path as it appears in the project, e.g. "config/database.php". */
  path: string;
  line?: number;
  column?: number;
}>();

const emit = defineEmits<{ open: [{ path: string; line?: number; column?: number }] }>();

const text = computed(() => (props.line ? `${props.path}:${props.line}` : props.path));
const name = computed(() => (props.line ? `Open ${props.path}, line ${props.line}` : `Open ${props.path}`));
</script>

<template>
  <button
    type="button"
    :aria-label="name"
    :title="text"
    class="inline-flex max-w-full items-center gap-1 rounded-sm border border-border-strong bg-control px-1.5 py-0.5 align-middle font-mono text-xs text-fg-code hover:bg-selected"
    @click="emit('open', { path, line, column })"
  >
    <FileCode
      class="size-3 shrink-0"
      aria-hidden="true"
    />
    <span class="truncate">{{ text }}</span>
  </button>
</template>
