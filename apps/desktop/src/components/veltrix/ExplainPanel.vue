<script setup lang="ts">
// A guided explanation (UX §12.2, persona "explanations with a learn-more depth"): a short
// answer always shown, more depth behind a disclosure, and optionally a guide on the web.
// The depth starts closed in guided mode and open in advanced mode ("full detail first",
// UX §7; E09-07), unless `defaultOpen` says otherwise.
import { ChevronDown, Info } from "@lucide/vue";
import { ref, useId } from "vue";
import { useI18n } from "vue-i18n";
import { useMode } from "@/composables/useMode";
import ExternalLink from "./ExternalLink.vue";

const props = withDefaults(
  defineProps<{
    title?: string;
    /** A guide on the web, opened through the core (https: only). */
    docsUrl?: string;
    docsLabel?: string;
    defaultOpen?: boolean;
  }>(),
  { title: undefined, docsUrl: undefined, docsLabel: undefined, defaultOpen: undefined },
);
const { t } = useI18n();

const { advanced } = useMode();
const open = ref(props.defaultOpen ?? advanced.value);
const moreId = useId();
</script>

<template>
  <div
    role="note"
    class="flex gap-3 rounded-lg bg-info-bg px-4 py-3 text-fg"
  >
    <Info
      class="mt-0.5 size-4 shrink-0 text-info"
      aria-hidden="true"
    />
    <div class="flex min-w-0 flex-col gap-2">
      <p
        v-if="title"
        class="font-semibold"
      >
        {{ title }}
      </p>
      <div><slot /></div>
      <div
        v-if="$slots.more"
        v-show="open"
        :id="moreId"
        class="flex flex-col gap-2 text-fg-secondary"
      >
        <slot name="more" />
      </div>
      <div
        v-if="$slots.more || docsUrl"
        class="flex flex-wrap items-center gap-4"
      >
        <button
          v-if="$slots.more"
          type="button"
          :aria-expanded="open"
          :aria-controls="moreId"
          class="inline-flex items-center gap-1 font-medium text-link underline-offset-4 hover:underline"
          @click="open = !open"
        >
          {{ open ? t("explain.showLess") : t("explain.learnMore") }}
          <ChevronDown
            :class="{ 'rotate-180': open }"
            class="size-4 transition-transform"
            aria-hidden="true"
          />
        </button>
        <ExternalLink
          v-if="docsUrl"
          :href="docsUrl"
        >
          {{ docsLabel ?? t("explain.readGuide") }}
        </ExternalLink>
      </div>
    </div>
  </div>
</template>
