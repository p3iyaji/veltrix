<script setup lang="ts">
// Container runtime (E09-06; Engine Spec §10.2): the runtime in use and how it was found, the
// others found, choosing one (runtime.select) or going back to automatic, and what the last
// capability check found, with the fixes runtime.guide gives for failures.
import type { RuntimeDetectResult } from "@veltrix/ipc-types";
import { RefreshCw } from "@lucide/vue";
import { computed, onMounted, ref } from "vue";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import type { CheckStatus } from "@/components/veltrix/status";
import { engine } from "@/ipc";
import { useSetupStore } from "@/stores/setup";

const setup = useSetupStore();
const detected = ref<RuntimeDetectResult>();
const error = ref<string>();
const busy = ref(false);

async function load() {
  try {
    detected.value = await engine.call("runtime.detect", {});
    error.value = undefined;
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}
onMounted(async () => {
  await load();
  if (!setup.guide) await setup.check();
});

async function choose(endpoint: string | null) {
  busy.value = true;
  try {
    detected.value = await engine.call("runtime.select", { endpoint });
    toast.success(endpoint ? "Runtime chosen" : "Back to automatic detection");
    await setup.check(true);
    await load();
  } catch (e) {
    toast.error("The runtime couldn't be chosen", { description: e instanceof Error ? e.message : String(e) });
  } finally {
    busy.value = false;
  }
}

async function checkAgain() {
  await setup.check(true);
  await load();
}

const CAPABILITIES: Record<string, string> = {
  api_version: "API version",
  architecture: "Processor architecture",
  image_pull: "Pulling images",
  networks_internal: "Private networks",
  volumes: "Volumes",
  resource_limits: "Memory and CPU limits",
  bind_mount: "Sharing your project folder",
  dns_isolation: "Network isolation for tests",
  save_load: "Saving and loading images",
  build: "Building images",
  buildkit: "BuildKit",
  cross_platform: "Building for other processors",
};
const STATUS: Record<string, CheckStatus> = { passed: "passed", failed: "failed", not_run: "not_run", info: "unknown" };
const SOURCES: Record<string, string> = { DOCKER_HOST: "the DOCKER_HOST variable", selected: "your choice" };
const source = (s: string) => SOURCES[s] ?? (s.startsWith("context:") ? `Docker context ${s.slice(8)}` : s);
const others = computed(() => detected.value?.candidates.filter((c) => c.endpoint !== detected.value?.endpoint) ?? []);
const STATES: Record<string, string> = {
  available: "Answering",
  too_old: "Too old",
  unreachable: "Not answering",
  missing: "Not running",
  unsupported: "Not supported",
};
</script>

<template>
  <div class="flex flex-col gap-8">
    <div
      v-if="error"
      role="alert"
      class="rounded-lg bg-danger-bg px-4 py-3 text-danger"
    >
      The runtime couldn't be read: {{ error }}
    </div>

    <section
      v-if="detected"
      class="flex flex-col gap-3"
      aria-labelledby="in-use"
    >
      <h3
        id="in-use"
        class="text-lg"
      >
        In use
      </h3>
      <div
        v-if="detected.runtime.state === 'ready'"
        data-runtime="in-use"
        class="flex flex-col gap-1 rounded-lg border border-border bg-raised px-5 py-4"
      >
        <p class="font-semibold">
          {{ detected.runtime.product }} {{ detected.runtime.version }}
        </p>
        <p class="text-fg-secondary">
          API {{ detected.runtime.api_version }} · {{ detected.runtime.os }}/{{ detected.runtime.arch }} ·
          {{ detected.selected_endpoint ? "chosen by you" : "found automatically" }}
        </p>
        <p class="font-mono text-sm text-fg-secondary">
          {{ detected.endpoint }}
        </p>
      </div>
      <p
        v-else
        class="text-fg-secondary"
      >
        {{ setup.guide?.title ?? "No container runtime is answering." }}
      </p>
      <div
        v-if="detected.selected_endpoint"
        class="flex items-center gap-3"
      >
        <Button
          variant="outline"
          :disabled="busy"
          @click="choose(null)"
        >
          Find it automatically
        </Button>
        <span class="text-sm text-fg-secondary">VELTRIX then uses the first runtime it finds.</span>
      </div>
    </section>

    <section
      v-if="others.length"
      class="flex flex-col gap-3"
      aria-labelledby="others"
    >
      <h3
        id="others"
        class="text-lg"
      >
        Also found
      </h3>
      <ul class="flex flex-col divide-y divide-border rounded-lg border border-border bg-raised">
        <li
          v-for="c in others"
          :key="c.endpoint"
          class="flex flex-wrap items-center justify-between gap-3 px-5 py-3"
        >
          <div class="flex min-w-0 flex-col">
            <span class="font-medium">{{ c.info ? `${c.info.product} ${c.info.version}` : source(c.source) }}</span>
            <span class="text-sm text-fg-secondary">{{ STATES[c.status] ?? c.status }} · found through {{ source(c.source) }}</span>
          </div>
          <Button
            v-if="c.status === 'available'"
            variant="outline"
            size="sm"
            :disabled="busy"
            :aria-label="`Use ${c.info?.product ?? c.endpoint}`"
            @click="choose(c.endpoint)"
          >
            Use
          </Button>
        </li>
      </ul>
    </section>

    <section
      class="flex flex-col gap-3"
      aria-labelledby="capabilities"
    >
      <div class="flex flex-wrap items-center justify-between gap-3">
        <h3
          id="capabilities"
          class="text-lg"
        >
          What it can do
        </h3>
        <Button
          variant="outline"
          :disabled="setup.checking"
          @click="checkAgain"
        >
          <RefreshCw
            class="size-4"
            aria-hidden="true"
          />
          {{ setup.checking ? "Checking…" : "Check again" }}
        </Button>
      </div>
      <p
        v-if="!detected?.capabilities"
        class="text-fg-secondary"
      >
        Not checked yet.
      </p>
      <ul
        v-else
        class="flex flex-col divide-y divide-border rounded-lg border border-border bg-raised"
      >
        <li
          v-for="cap in detected.capabilities.capabilities"
          :key="cap.id"
          class="flex flex-wrap items-center justify-between gap-3 px-5 py-2.5"
        >
          <span>{{ CAPABILITIES[cap.id] ?? cap.id }}<span
            v-if="cap.detail"
            class="text-fg-secondary"
          > · {{ cap.detail }}</span></span>
          <StatusBadge :status="STATUS[cap.status] ?? 'unknown'" />
        </li>
      </ul>
      <div
        v-for="fix in setup.guide?.fixes ?? []"
        :key="fix.capability"
        class="flex flex-col gap-1 rounded-md bg-sunken px-4 py-3"
      >
        <span class="font-semibold">{{ fix.title }}</span>
        <p class="text-fg-secondary">
          {{ fix.detail }}
        </p>
        <ol class="flex list-decimal flex-col gap-1 pl-5">
          <li
            v-for="step in fix.steps"
            :key="step"
          >
            {{ step }}
          </li>
        </ol>
      </div>
    </section>
  </div>
</template>
