<script setup lang="ts">
// The one suggested next action of a project or environment (UX P1). brand.navy on light,
// bg.selected on dark (the `next` tokens). Readiness chips and the like go in the slot. With no
// action label it only says what's next, for steps that aren't available yet (E11-03).
import { useId } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";

withDefaults(
  defineProps<{
    title: string;
    /** The button's label; without one there's no button (the step isn't available yet). */
    actionLabel?: string;
    description?: string;
    eyebrow?: string;
    /** The action changes production: the orange production button (UX §12.1). */
    production?: boolean;
  }>(),
  { actionLabel: undefined, eyebrow: undefined, description: undefined },
);
const { t } = useI18n();

const emit = defineEmits<{ action: [] }>();
const id = useId();
</script>

<template>
  <section
    :aria-labelledby="id"
    class="flex flex-col gap-4 rounded-xl border border-next-border bg-next px-6 py-5 text-next-fg"
  >
    <div class="flex flex-wrap items-center justify-between gap-4">
      <div class="flex min-w-0 flex-col gap-1">
        <span class="text-xs font-semibold tracking-widest text-next-accent uppercase">{{ eyebrow ?? t("nextAction.eyebrow") }}</span>
        <h2
          :id="id"
          class="text-lg"
        >
          {{ title }}
        </h2>
        <p
          v-if="description"
          class="text-next-fg-secondary"
        >
          {{ description }}
        </p>
      </div>
      <Button
        v-if="actionLabel"
        :variant="production ? 'production' : 'default'"
        @click="emit('action')"
      >
        {{ actionLabel }}
      </Button>
    </div>
    <slot />
  </section>
</template>
