<script setup lang="ts">
// Diagnostics (UX S-24; E09-06): the engine's state at a glance, detailed logging for a while
// (engine.debug_logging), and a summary to copy into a support request. The full doctor
// report comes with E03-08.
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { engine } from "@/ipc";
import { fullTime } from "@/lib/time";
import { useEngineStore } from "@/stores/engine";

const engineStore = useEngineStore();
const { t } = useI18n();
const d = computed(() => engineStore.details);
const debugUntil = ref<string | null>();
const busy = ref(false);

const debugging = computed(() => (debugUntil.value !== undefined ? debugUntil.value !== null : d.value?.log_level === "debug"));

async function setDebug(enabled: boolean) {
  busy.value = true;
  try {
    const r = await engine.call("engine.debug_logging", { enabled });
    debugUntil.value = r.level === "debug" ? r.debug_until : null;
    await engineStore.refresh();
  } catch (e) {
    toast.error(t("settings.diagnostics.loggingFailed"), { description: e instanceof Error ? e.message : String(e) });
  } finally {
    busy.value = false;
  }
}

/**
 * What to paste into a support request: no paths, hosts or secrets (engine.status has none).
 * It is for VELTRIX's maintainers, so it stays in English whatever the UI's language.
 */
const summary = computed(() => {
  const s = d.value;
  if (!s) return "";
  return [
    `VELTRIX engine ${s.engine_version} (protocol ${s.protocol})`,
    `Engine: ${s.state}, ${s.active_jobs} active job(s), logging ${s.log_level}`,
    `Git: ${s.git.state}${s.git.version ? ` ${s.git.version}` : ""}${s.git.code ? ` (${s.git.code})` : ""}`,
    `Runtime: ${s.runtime.state}${s.runtime.product ? ` ${s.runtime.product} ${s.runtime.version ?? ""}`.trimEnd() : ""}${s.runtime.code ? ` (${s.runtime.code})` : ""}`,
    `Vault: ${s.vault.state}${s.vault.code ? ` (${s.vault.code})` : ""}`,
    `System: ${navigator.userAgent}`,
  ].join("\n");
});

async function copy() {
  try {
    await navigator.clipboard.writeText(summary.value);
    toast.success(t("common.copied"));
  } catch {
    toast.error(t("settings.diagnostics.copyFailed"));
  }
}
</script>

<template>
  <div class="flex flex-col gap-8">
    <section
      class="flex flex-col gap-3"
      aria-labelledby="summary"
    >
      <div class="flex items-center justify-between gap-3">
        <h3
          id="summary"
          class="text-lg"
        >
          {{ t("settings.diagnostics.summary") }}
        </h3>
        <Button
          variant="outline"
          :disabled="!summary"
          @click="copy"
        >
          {{ t("common.copy") }}
        </Button>
      </div>
      <pre
        v-if="summary"
        data-diagnostics="summary"
        class="overflow-x-auto rounded-lg bg-sunken px-4 py-3 font-mono text-sm whitespace-pre-wrap"
      >{{ summary }}</pre>
      <p
        v-else
        class="text-fg-secondary"
      >
        {{ t("settings.diagnostics.notConnected") }}
      </p>
      <p class="text-sm text-fg-secondary">
        {{ t("settings.diagnostics.summaryNote") }}
      </p>
    </section>

    <section
      class="flex items-start justify-between gap-6"
      aria-labelledby="debug"
    >
      <div class="flex flex-col gap-1">
        <h3
          id="debug"
          class="text-lg"
        >
          {{ t("settings.diagnostics.debugTitle") }}
        </h3>
        <p
          id="debug-help"
          class="text-fg-secondary"
        >
          {{ t("settings.diagnostics.debugHelp") }}
          <template v-if="debugging && debugUntil">
            {{ t("settings.diagnostics.debugUntil", { time: fullTime(new Date(debugUntil)) }) }}
          </template>
        </p>
      </div>
      <Switch
        :model-value="debugging"
        :disabled="busy || !d"
        aria-labelledby="debug"
        aria-describedby="debug-help"
        @update:model-value="setDebug"
      />
    </section>
  </div>
</template>
