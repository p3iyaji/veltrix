<script setup lang="ts">
// Placeholder status line until the real shell (E09-01) and its components (E09-03).
import { useI18n } from "vue-i18n";
import type { EngineStatus } from "../engine";

defineProps<{ status: EngineStatus }>();
const { t } = useI18n();
</script>

<template>
  <!-- Not a live region: the shell announces the engine's state (lib/announcer.ts). -->
  <section class="engine">
    <p v-if="status.state === 'connecting'">
      {{ t("engine.status.connecting") }}
    </p>
    <p v-else-if="status.state === 'connected'">
      {{
        status.reused
          ? t("engine.status.connectedReused", { version: status.engine_version })
          : t("engine.status.connected", { version: status.engine_version })
      }}
    </p>
    <p v-else-if="status.state === 'restarting'">
      {{ t("engine.status.restarting") }}
    </p>
    <p v-else-if="status.state === 'stopped'">
      {{ t("engine.status.stopped") }}
    </p>
    <p v-else-if="status.state === 'unavailable'">
      {{ t("engine.status.unavailable") }}
    </p>
    <div
      v-else-if="status.state === 'failed'"
      role="alert"
    >
      <p>{{ t("engine.status.failed", { reason: status.diagnostics.reason }) }}</p>
      <p>
        <i18n-t keypath="engine.status.doctor">
          <template #command>
            <code>{{ status.diagnostics.doctor_command }}</code>
          </template>
        </i18n-t>
        {{ " " }}<i18n-t
          v-if="status.diagnostics.log_path"
          keypath="engine.status.log"
          tag="span"
        >
          <template #path>
            <code>{{ status.diagnostics.log_path }}</code>
          </template>
        </i18n-t>
      </p>
      <pre v-if="status.diagnostics.stderr_tail.length">{{ status.diagnostics.stderr_tail.join("\n") }}</pre>
      <details v-if="status.diagnostics.log_tail.length">
        <summary>{{ t("engine.status.logTail", { count: status.diagnostics.log_tail.length }) }}</summary>
        <pre>{{ status.diagnostics.log_tail.join("\n") }}</pre>
      </details>
    </div>
  </section>
</template>

<style scoped>
pre {
  max-height: 20rem;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
