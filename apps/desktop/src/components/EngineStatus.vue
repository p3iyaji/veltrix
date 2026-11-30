<script setup lang="ts">
// Placeholder status line until the real shell (E09-01) and its components (E09-03).
import type { EngineStatus } from "../engine";

defineProps<{ status: EngineStatus }>();
</script>

<template>
  <section
    aria-live="polite"
    class="engine"
  >
    <p v-if="status.state === 'connecting'">
      Starting the engine…
    </p>
    <p v-else-if="status.state === 'connected'">
      Engine {{ status.engine_version }} running<span v-if="status.reused"> (already started)</span>.
    </p>
    <p v-else-if="status.state === 'restarting'">
      The engine stopped unexpectedly; restarting it…
    </p>
    <p v-else-if="status.state === 'stopped'">
      The engine has stopped.
    </p>
    <p v-else-if="status.state === 'unavailable'">
      Open VELTRIX as the desktop app to use the engine.
    </p>
    <div
      v-else-if="status.state === 'failed'"
      role="alert"
    >
      <p>The engine couldn't be started: {{ status.diagnostics.reason }}</p>
      <p>
        To check your system, run <code>{{ status.diagnostics.doctor_command }}</code>.
        <span v-if="status.diagnostics.log_path">Engine log: <code>{{ status.diagnostics.log_path }}</code></span>
      </p>
      <pre v-if="status.diagnostics.stderr_tail.length">{{ status.diagnostics.stderr_tail.join("\n") }}</pre>
      <details v-if="status.diagnostics.log_tail.length">
        <summary>Last {{ status.diagnostics.log_tail.length }} lines of the engine log</summary>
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
