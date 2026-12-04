<script setup lang="ts">
// A readiness or check result (UX §10.1, FR-16): icon, label and colour together, so colour
// is never the only signal (NFR-19). Not run and Unknown never use the success colour.
import { Check, Circle, CircleHelp, TriangleAlert, X } from "@lucide/vue";
import { computed } from "vue";
import { STATUS_LOOKS, type CheckStatus } from "./status";

const props = defineProps<{
  status: CheckStatus;
  /** Replaces the status word, e.g. "Tests passed". It must still say the status. */
  label?: string;
}>();

const icons = { passed: Check, failed: X, warning: TriangleAlert, not_run: Circle, unknown: CircleHelp };
const look = computed(() => STATUS_LOOKS[props.status]);
</script>

<template>
  <span
    :data-status="status"
    :class="look.class"
    class="inline-flex max-w-full items-center gap-1.5 rounded-full px-2.5 py-0.5 text-sm font-medium"
  >
    <component
      :is="icons[status]"
      class="size-3.5 shrink-0"
      aria-hidden="true"
    />
    <span class="truncate">{{ label ?? look.label }}</span>
  </span>
</template>
