<script setup lang="ts">
// An error as UX §11.2 lays it out (E09-10): what happened, why, what to do, and a details
// toggle with the code, correlation ID and technical message. Guided mode starts with the
// explanation and hides the details; advanced mode shows the details first (UX §7).
import { ChevronDown, CircleX } from "@lucide/vue";
import { computed, ref, useId } from "vue";
import { useI18n } from "vue-i18n";
import { useMode } from "@/composables/useMode";
import { explain } from "@/lib/errors";

const props = withDefaults(
  defineProps<{
    error: unknown;
    /** What failed, from the user's side ("The runtime couldn't be chosen"). */
    context?: string;
    /** Smaller, for rows and popovers. */
    compact?: boolean;
  }>(),
  { context: undefined, compact: false },
);
defineSlots<{ actions?: () => unknown }>();

const { t } = useI18n();
const { advanced } = useMode();
const x = computed(() => explain(props.error));
const open = ref(advanced.value);
const detailsId = useId();
</script>

<template>
  <div
    role="alert"
    data-error
    :data-code="x.code"
    :class="compact ? 'gap-1 px-3 py-2 text-sm' : 'gap-2 px-4 py-3'"
    class="flex rounded-lg bg-danger-bg text-fg"
  >
    <CircleX
      :class="compact ? 'mt-0.5 size-3.5' : 'mt-0.5 size-4'"
      class="shrink-0 text-danger"
      aria-hidden="true"
    />
    <div
      :class="compact ? 'gap-1' : 'gap-2'"
      class="flex min-w-0 flex-1 flex-col"
    >
      <p class="font-semibold text-danger">
        {{ context ?? x.title }}
      </p>
      <div
        :class="advanced ? 'order-2' : 'order-1'"
        class="flex flex-col gap-1"
      >
        <p v-if="context">
          {{ t("error.sentence", { text: x.title }) }}
        </p>
        <p v-if="x.why">
          {{ x.why }}
        </p>
        <p v-if="x.fix">
          {{ x.fix }}
        </p>
        <div
          v-if="$slots.actions"
          class="flex flex-wrap gap-2 pt-1"
        >
          <slot name="actions" />
        </div>
      </div>
      <div
        :class="advanced ? 'order-1' : 'order-2'"
        class="flex flex-col gap-1"
      >
        <button
          type="button"
          :aria-expanded="open"
          :aria-controls="detailsId"
          class="inline-flex items-center gap-1 self-start text-sm font-medium text-link underline-offset-4 hover:underline"
          @click="open = !open"
        >
          {{ open ? t("error.hideDetails") : t("error.showDetails") }}
          <ChevronDown
            :class="{ 'rotate-180': open }"
            class="size-4 transition-transform"
            aria-hidden="true"
          />
        </button>
        <dl
          v-show="open"
          :id="detailsId"
          class="grid grid-cols-[max-content_1fr] gap-x-3 gap-y-1 text-sm"
        >
          <template v-if="x.code">
            <dt class="text-fg-secondary">
              {{ t("error.code") }}
            </dt>
            <dd class="font-mono break-all">
              {{ x.code }}
            </dd>
          </template>
          <template v-if="x.correlationId">
            <dt class="text-fg-secondary">
              {{ t("error.correlation") }}
            </dt>
            <dd class="font-mono break-all">
              {{ x.correlationId }}
            </dd>
          </template>
          <dt class="text-fg-secondary">
            {{ t("error.message") }}
          </dt>
          <dd class="font-mono break-all">
            {{ x.message }}
          </dd>
        </dl>
      </div>
    </div>
  </div>
</template>
