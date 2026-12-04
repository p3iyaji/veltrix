<script setup lang="ts">
// Container runtime (E09-06; Engine Spec §10.2): the runtime in use and how it was found, the
// others found, choosing one (runtime.select) or going back to automatic, and what the last
// capability check found, with the fixes runtime.guide gives for failures.
import type { RuntimeDetectResult } from "@veltrix/ipc-types";
import { RefreshCw } from "@lucide/vue";
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import type { CheckStatus } from "@/components/veltrix/status";
import { engine } from "@/ipc";
import { useSetupStore } from "@/stores/setup";

const setup = useSetupStore();
const { t } = useI18n();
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
    toast.success(endpoint ? t("settings.runtime.chosen") : t("settings.runtime.automaticAgain"));
    await setup.check(true);
    await load();
  } catch (e) {
    toast.error(t("settings.runtime.chooseFailed"), { description: e instanceof Error ? e.message : String(e) });
  } finally {
    busy.value = false;
  }
}

async function checkAgain() {
  await setup.check(true);
  await load();
}

// Names for what the engine reports; anything new shows its ID until it gets one.
const CAPABILITIES: Readonly<Record<string, string>> = {
  get api_version() { return t("settings.runtime.capability.api_version"); },
  get architecture() { return t("settings.runtime.capability.architecture"); },
  get image_pull() { return t("settings.runtime.capability.image_pull"); },
  get networks_internal() { return t("settings.runtime.capability.networks_internal"); },
  get volumes() { return t("settings.runtime.capability.volumes"); },
  get resource_limits() { return t("settings.runtime.capability.resource_limits"); },
  get bind_mount() { return t("settings.runtime.capability.bind_mount"); },
  get dns_isolation() { return t("settings.runtime.capability.dns_isolation"); },
  get save_load() { return t("settings.runtime.capability.save_load"); },
  get build() { return t("settings.runtime.capability.build"); },
  get buildkit() { return t("settings.runtime.capability.buildkit"); },
  get cross_platform() { return t("settings.runtime.capability.cross_platform"); },
};
const STATUS: Record<string, CheckStatus> = { passed: "passed", failed: "failed", not_run: "not_run", info: "unknown" };
function source(s: string): string {
  if (s === "DOCKER_HOST") return t("settings.runtime.source.DOCKER_HOST");
  if (s === "selected") return t("settings.runtime.source.selected");
  return s.startsWith("context:") ? t("settings.runtime.source.context", { name: s.slice(8) }) : s;
}
const others = computed(() => detected.value?.candidates.filter((c) => c.endpoint !== detected.value?.endpoint) ?? []);
const STATES: Readonly<Record<string, string>> = {
  get available() { return t("settings.runtime.state.available"); },
  get too_old() { return t("settings.runtime.state.too_old"); },
  get unreachable() { return t("settings.runtime.state.unreachable"); },
  get missing() { return t("settings.runtime.state.missing"); },
  get unsupported() { return t("settings.runtime.state.unsupported"); },
};
</script>

<template>
  <div class="flex flex-col gap-8">
    <div
      v-if="error"
      role="alert"
      class="rounded-lg bg-danger-bg px-4 py-3 text-danger"
    >
      {{ t("settings.runtime.readFailed", { error }) }}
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
        {{ t("settings.runtime.inUse") }}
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
          {{
            t("settings.runtime.details", {
              api: detected.runtime.api_version,
              os: detected.runtime.os,
              arch: detected.runtime.arch,
              how: detected.selected_endpoint ? "chosen" : "automatic",
            })
          }}
        </p>
        <p class="font-mono text-sm text-fg-secondary">
          {{ detected.endpoint }}
        </p>
      </div>
      <p
        v-else
        class="text-fg-secondary"
      >
        {{ setup.guide?.title ?? t("settings.runtime.noneAnswering") }}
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
          {{ t("settings.runtime.findAutomatically") }}
        </Button>
        <span class="text-sm text-fg-secondary">{{ t("settings.runtime.automaticHelp") }}</span>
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
        {{ t("settings.runtime.alsoFound") }}
      </h3>
      <ul class="flex flex-col divide-y divide-border rounded-lg border border-border bg-raised">
        <li
          v-for="c in others"
          :key="c.endpoint"
          class="flex flex-wrap items-center justify-between gap-3 px-5 py-3"
        >
          <div class="flex min-w-0 flex-col">
            <span class="font-medium">{{ c.info ? `${c.info.product} ${c.info.version}` : source(c.source) }}</span>
            <span class="text-sm text-fg-secondary">{{ t("settings.runtime.candidate", { state: STATES[c.status] ?? c.status, source: source(c.source) }) }}</span>
          </div>
          <Button
            v-if="c.status === 'available'"
            variant="outline"
            size="sm"
            :disabled="busy"
            :aria-label="t('settings.runtime.useLabel', { name: c.info?.product ?? c.endpoint })"
            @click="choose(c.endpoint)"
          >
            {{ t("settings.runtime.use") }}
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
          {{ t("settings.runtime.capabilitiesTitle") }}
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
          {{ setup.checking ? t("common.checking") : t("common.checkAgain") }}
        </Button>
      </div>
      <p
        v-if="!detected?.capabilities"
        class="text-fg-secondary"
      >
        {{ t("settings.runtime.notChecked") }}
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
          >{{ t("common.listSeparator") }}{{ cap.detail }}</span></span>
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
