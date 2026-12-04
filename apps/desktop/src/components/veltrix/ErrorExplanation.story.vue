<script setup lang="ts">
import { EngineError } from "@veltrix/ipc-client";
import ErrorExplanation from "./ErrorExplanation.vue";

const starting = new EngineError({
  code: -32000,
  message: "engine is starting",
  data: {
    code: "ENGINE_STARTING",
    message: "the engine is still starting",
    retryable: true,
    explanation_id: "engine.starting",
    correlation_id: "0190f6a0-0000-7000-8000-000000000001",
  },
});
</script>

<template>
  <div class="flex max-w-2xl flex-col gap-3">
    <ErrorExplanation :error="starting" />
    <ErrorExplanation
      :error="starting"
      context="The runtime couldn't be chosen"
      compact
    />
    <ErrorExplanation :error="new Error('fetch failed')" />
  </div>
</template>
