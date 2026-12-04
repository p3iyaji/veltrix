<script setup lang="ts">
// Deployment and run steps (UX §12.2): an ordered list, the current step marked for assistive
// technology (aria-current="step"), and state changes announced through the app's throttled
// live region, not every update (UX §10.3, §13.1; lib/announcer.ts).
import { Ban, Check, CircleDashed, LoaderCircle, Minus, X } from "@lucide/vue";
import { useId, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useAnnouncer } from "@/lib/announcer";
import { STEP_STATE_LABELS, type TimelineStep } from "./status";

const props = withDefaults(defineProps<{ steps: TimelineStep[]; label?: string }>(), {
  label: undefined,
});
const { t } = useI18n();

const icons = {
  done: { icon: Check, class: "text-success-solid" },
  running: { icon: LoaderCircle, class: "text-progress animate-spin" },
  pending: { icon: CircleDashed, class: "text-fg-secondary" },
  failed: { icon: X, class: "text-danger" },
  skipped: { icon: Minus, class: "text-fg-secondary" },
  cancelled: { icon: Ban, class: "text-fg-secondary" },
} as const;

const { announce } = useAnnouncer(`timeline:${useId()}`);
watch(
  () => props.steps.map((s) => [s.id, s.state, s.label] as const),
  (now, before) => {
    const was = new Map(before.map(([id, state]) => [id, state]));
    const changed = now.filter(([id, state]) => was.has(id) && was.get(id) !== state);
    if (changed.length) {
      announce(
        changed
          .map(([, state, label]) => t("steps.announce", { label, state: STEP_STATE_LABELS[state] }))
          .join(t("steps.announceSeparator")),
      );
    }
  },
);
</script>

<template>
  <div>
    <ol
      :aria-label="label ?? t('steps.label')"
      class="flex flex-col"
    >
      <li
        v-for="step in steps"
        :key="step.id"
        :aria-current="step.state === 'running' ? 'step' : undefined"
        :data-state="step.state"
        :class="
          step.state === 'running'
            ? 'my-1 rounded-lg bg-progress-bg px-3 text-progress'
            : 'border-b border-border-subtle last:border-b-0'
        "
        class="grid grid-cols-[20px_minmax(0,11rem)_3.5rem_minmax(0,1fr)] items-center gap-3 py-2.5"
      >
        <component
          :is="icons[step.state].icon"
          :class="icons[step.state].class"
          class="size-4"
          aria-hidden="true"
        />
        <span
          :class="{
            'font-semibold': step.state !== 'pending',
            'text-fg-secondary': step.state === 'pending' || step.state === 'skipped' || step.state === 'cancelled',
            'text-danger': step.state === 'failed',
          }"
        >
          {{ step.label }}<span class="sr-only">{{ t("steps.stateSuffix", { state: STEP_STATE_LABELS[step.state] }) }}</span>
        </span>
        <span
          :class="step.state === 'running' ? 'text-progress' : 'text-fg-secondary'"
          class="font-mono text-xs"
        >{{ step.time }}</span>
        <span
          :class="step.state === 'running' ? 'text-progress' : 'text-fg-secondary'"
          class="flex min-w-0 flex-col gap-1.5"
        >
          <span
            v-if="step.detail"
            class="truncate"
          >{{ step.detail }}</span>
          <span
            v-if="step.state === 'running' && step.progress !== undefined"
            role="progressbar"
            :aria-label="t('steps.progress', { label: step.label })"
            :aria-valuenow="Math.round(step.progress)"
            aria-valuemin="0"
            aria-valuemax="100"
            class="block h-1 w-full max-w-40 overflow-hidden rounded-full bg-raised"
          >
            <span
              class="block h-full bg-progress-solid transition-[width]"
              :style="{ width: `${Math.min(100, Math.max(0, step.progress))}%` }"
            />
          </span>
        </span>
      </li>
    </ol>
  </div>
</template>
