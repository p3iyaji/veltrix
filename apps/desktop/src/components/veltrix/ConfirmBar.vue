<script setup lang="ts">
// Inline confirmation for low-risk actions the engine doesn't confirm itself (UX §12.2), such
// as discarding a draft. Never for high-risk or secret-write operations: the core confirms
// those in a native dialog (Engine Spec §4.11). Focus moves into the bar when it appears, to
// Cancel when the action is destructive; Escape cancels.
import { LoaderCircle } from "@lucide/vue";
import { onMounted, ref, useId } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";

const props = withDefaults(
  defineProps<{
    message: string;
    confirmLabel: string;
    cancelLabel?: string;
    /** `danger` for destructive actions: danger colours, and focus starts on Cancel. */
    tone?: "default" | "danger";
    /** The action is running: buttons are disabled. */
    busy?: boolean;
    /** Move focus into the bar when it appears. */
    autofocus?: boolean;
  }>(),
  { cancelLabel: undefined, tone: "default", busy: false, autofocus: true },
);
const { t } = useI18n();

const emit = defineEmits<{ confirm: []; cancel: [] }>();
const id = useId();
const root = ref<HTMLElement>();

onMounted(() => {
  if (!props.autofocus) return;
  const which = props.tone === "danger" ? "cancel" : "confirm";
  root.value?.querySelector<HTMLElement>(`[data-action="${which}"]`)?.focus();
});

function onEscape() {
  if (!props.busy) emit("cancel");
}
</script>

<template>
  <div
    ref="root"
    role="group"
    :aria-labelledby="id"
    :aria-busy="busy || undefined"
    :class="tone === 'danger' ? 'border-danger/40 bg-danger-bg' : 'border-border-strong bg-raised'"
    class="flex flex-wrap items-center gap-3 rounded-lg border px-4 py-3"
    @keydown.esc.stop="onEscape"
  >
    <p
      :id="id"
      :class="tone === 'danger' ? 'text-danger' : 'text-fg'"
      class="min-w-0 flex-1 font-medium"
    >
      {{ message }}
    </p>
    <div class="flex gap-2">
      <Button
        data-action="cancel"
        variant="secondary"
        :disabled="busy"
        @click="emit('cancel')"
      >
        {{ cancelLabel ?? t("confirm.cancel") }}
      </Button>
      <Button
        data-action="confirm"
        :variant="tone === 'danger' ? 'destructive' : 'default'"
        :disabled="busy"
        @click="emit('confirm')"
      >
        <LoaderCircle
          v-if="busy"
          class="animate-spin"
          aria-hidden="true"
        />
        {{ confirmLabel }}
      </Button>
    </div>
  </div>
</template>
