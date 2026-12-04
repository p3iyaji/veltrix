<script setup lang="ts">
// The engine status (UX §4): green ready, amber starting or finishing jobs, red not running
// (with Restart and Diagnostics). The details show the engine, container runtime and Git.
import { storeToRefs } from "pinia";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import EngineStatusLine from "@/components/EngineStatus.vue";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { useAnnouncer } from "@/lib/announcer";
import { useEngineStore } from "@/stores/engine";

const engineStore = useEngineStore();
const { t } = useI18n();
const { status, details, level, label } = storeToRefs(engineStore);

const dot = computed(
  () =>
    ({
      ready: "bg-success-solid",
      busy: "bg-warning-solid",
      down: "bg-danger-solid",
      outside: "bg-neutral-solid",
    })[level.value],
);

const runtime = computed(() => {
  const r = details.value?.runtime;
  if (!r || r.state === "checking") return t("engine.indicator.checking");
  if (r.state === "unavailable") return r.message ?? t("engine.indicator.notFound");
  return [r.product, r.version].filter(Boolean).join(" ") || t("engine.indicator.ready");
});

const git = computed(() => {
  const g = details.value?.git;
  if (!g || g.state === "checking") return t("engine.indicator.checking");
  if (g.state === "unavailable") return g.message ?? t("engine.indicator.notFound");
  return g.version ? t("engine.indicator.gitVersion", { version: g.version }) : t("engine.indicator.ready");
});

const explanation = computed(() => {
  const s = status.value;
  switch (s.state) {
    case "connecting":
      return t("engine.indicator.explain.connecting");
    case "restarting":
      return t("engine.indicator.explain.restarting", { reason: s.reason });
    case "stopped":
      return t("engine.indicator.explain.stopped");
    case "failed":
      return t("engine.indicator.explain.failed", { reason: s.diagnostics.reason });
    case "unavailable":
      return t("engine.indicator.explain.unavailable");
    default:
      return "";
  }
});

// The engine's state is announced when it changes, at most every 2 s (UX §13.1).
const { announce } = useAnnouncer("engine");
watch(label, (now) => announce(now));

const diagnosticsOpen = ref(false);
const restartError = ref<unknown>();
async function restart() {
  restartError.value = undefined;
  try {
    await engineStore.restart();
  } catch (e) {
    restartError.value = e;
  }
}
</script>

<template>
  <Popover>
    <PopoverTrigger as-child>
      <button
        type="button"
        data-shell="engine"
        :data-level="level"
        class="inline-flex h-8 items-center gap-2 rounded-md border bg-raised px-3 text-sm font-medium text-fg"
      >
        <span
          :class="dot"
          class="size-2 rounded-full"
          aria-hidden="true"
        />
        {{ label }}
      </button>
    </PopoverTrigger>
    <PopoverContent
      align="end"
      class="flex w-80 flex-col gap-3"
    >
      <h2 class="text-md">
        {{ label }}
      </h2>
      <dl
        v-if="status.state === 'connected'"
        class="grid grid-cols-[6rem_1fr] gap-x-3 gap-y-1.5 text-sm"
      >
        <dt class="text-fg-secondary">
          {{ t("engine.indicator.engine") }}
        </dt>
        <dd>{{ status.engine_version }}</dd>
        <dt class="text-fg-secondary">
          {{ t("engine.indicator.containers") }}
        </dt>
        <dd>{{ runtime }}</dd>
        <dt class="text-fg-secondary">
          {{ t("engine.indicator.git") }}
        </dt>
        <dd>{{ git }}</dd>
      </dl>
      <p
        v-else
        class="text-sm text-fg-secondary"
      >
        {{ explanation }}
      </p>
      <div
        v-if="level === 'down'"
        class="flex gap-2"
      >
        <Button
          size="sm"
          @click="restart"
        >
          {{ t("common.restart") }}
        </Button>
        <Button
          v-if="status.state === 'failed'"
          size="sm"
          variant="secondary"
          @click="diagnosticsOpen = true"
        >
          {{ t("common.diagnostics") }}
        </Button>
      </div>
      <ErrorExplanation
        v-if="restartError"
        :error="restartError"
        :context="t('engine.indicator.restartFailed')"
        compact
      />
    </PopoverContent>
  </Popover>
  <Dialog v-model:open="diagnosticsOpen">
    <DialogContent class="max-w-2xl">
      <DialogHeader>
        <DialogTitle>{{ t("engine.indicator.diagnosticsTitle") }}</DialogTitle>
        <DialogDescription>{{ t("engine.indicator.diagnosticsDescription") }}</DialogDescription>
      </DialogHeader>
      <EngineStatusLine
        :status="status"
        class="text-sm"
      />
    </DialogContent>
  </Dialog>
</template>
