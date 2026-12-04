<script setup lang="ts">
// A term in the words of the mode in effect (UX §11.3; E09-07): the guided term in guided
// mode, the technical one in advanced mode, with the other in a tooltip. `lower` starts it
// in lower case, for use mid-sentence; `projectId` names the project if the route doesn't.
import { computed } from "vue";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { useMode } from "@/composables/useMode";
import { TERMS, type TermId } from "@/lib/terms";

const props = defineProps<{ id: TermId; lower?: boolean; projectId?: string }>();
const { guided } = useMode(() => props.projectId);

const term = computed(() => TERMS[props.id]);
const shown = computed(() => {
  const text = guided.value ? term.value.guided : term.value.technical;
  // Acronyms (DAG) keep their capitals.
  return props.lower && text !== text.toUpperCase() ? text.charAt(0).toLowerCase() + text.slice(1) : text;
});
const other = computed(() =>
  guided.value ? `Technical term: ${term.value.technical}` : `In guided mode: ${term.value.guided}`,
);
</script>

<template>
  <Tooltip>
    <TooltipTrigger as-child>
      <span
        :data-term="id"
        tabindex="0"
        class="cursor-help underline decoration-dotted underline-offset-4"
      >{{ shown }}</span>
    </TooltipTrigger>
    <TooltipContent>{{ other }}</TooltipContent>
  </Tooltip>
</template>
