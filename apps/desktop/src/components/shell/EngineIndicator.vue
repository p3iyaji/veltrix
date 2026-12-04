<script setup lang="ts">
// The engine status (UX §4): green ready, amber starting or finishing jobs, red not running
// (with Restart and Diagnostics). The details show the engine, container runtime and Git.
import { storeToRefs } from "pinia";
import { computed, ref } from "vue";
import EngineStatusLine from "@/components/EngineStatus.vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { useEngineStore } from "@/stores/engine";

const engineStore = useEngineStore();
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
  if (!r || r.state === "checking") return "Checking…";
  if (r.state === "unavailable") return r.message ?? "Not found";
  return [r.product, r.version].filter(Boolean).join(" ") || "Ready";
});

const git = computed(() => {
  const g = details.value?.git;
  if (!g || g.state === "checking") return "Checking…";
  if (g.state === "unavailable") return g.message ?? "Not found";
  return g.version ? `Git ${g.version}` : "Ready";
});

const explanation = computed(() => {
  const s = status.value;
  switch (s.state) {
    case "connecting":
      return "Looking for the engine, or starting it.";
    case "restarting":
      return `The engine stopped unexpectedly (${s.reason}). Starting it again.`;
    case "stopped":
      return "The engine has stopped. Restart it to carry on.";
    case "failed":
      return `The engine couldn't be started: ${s.diagnostics.reason}`;
    case "unavailable":
      return "Open VELTRIX as the desktop app to use the engine.";
    default:
      return "";
  }
});

const diagnosticsOpen = ref(false);
const restartError = ref<string>();
async function restart() {
  restartError.value = undefined;
  try {
    await engineStore.restart();
  } catch (e) {
    restartError.value = e instanceof Error ? e.message : String(e);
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
          Engine
        </dt>
        <dd>{{ status.engine_version }}</dd>
        <dt class="text-fg-secondary">
          Containers
        </dt>
        <dd>{{ runtime }}</dd>
        <dt class="text-fg-secondary">
          Git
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
          Restart
        </Button>
        <Button
          v-if="status.state === 'failed'"
          size="sm"
          variant="secondary"
          @click="diagnosticsOpen = true"
        >
          Diagnostics
        </Button>
      </div>
      <p
        v-if="restartError"
        role="alert"
        class="text-sm text-danger"
      >
        {{ restartError }}
      </p>
    </PopoverContent>
  </Popover>
  <p
    class="sr-only"
    aria-live="polite"
  >
    {{ label }}
  </p>
  <Dialog v-model:open="diagnosticsOpen">
    <DialogContent class="max-w-2xl">
      <DialogHeader>
        <DialogTitle>Engine diagnostics</DialogTitle>
        <DialogDescription>Why the engine couldn't be started, and where its logs are.</DialogDescription>
      </DialogHeader>
      <EngineStatusLine
        :status="status"
        class="text-sm"
      />
    </DialogContent>
  </Dialog>
</template>
