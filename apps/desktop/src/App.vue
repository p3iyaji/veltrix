<script setup lang="ts">
// Placeholder shell. The real app skeleton (Pinia, router, typed IPC client) is backlog story
// E09-01; screens follow the UX information architecture.
import { onMounted, onUnmounted, ref } from "vue";
import EngineStatusLine from "./components/EngineStatus.vue";
import { watchEngine, type EngineStatus } from "./engine";

const tagline = "Build. Test. Ship.";
const engine = ref<EngineStatus>({ state: "connecting" });
let stop: (() => void) | undefined;

onMounted(async () => {
  stop = await watchEngine((s) => (engine.value = s));
});
onUnmounted(() => stop?.());
</script>

<template>
  <main>
    <h1>VELTRIX</h1>
    <p>{{ tagline }}</p>
    <EngineStatusLine :status="engine" />
  </main>
</template>
