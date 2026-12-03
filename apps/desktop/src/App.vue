<script setup lang="ts">
// The app skeleton (E09-01): Pinia stores, the router, and the engine IPC client (./ipc.ts).
import { onMounted, onUnmounted } from "vue";
import { RouterView } from "vue-router";
import { Toaster } from "./components/ui/sonner";
import { TooltipProvider } from "./components/ui/tooltip";
import { useEngineStore } from "./stores/engine";

const engineStore = useEngineStore();
onMounted(() => void engineStore.start());
onUnmounted(() => engineStore.stopWatching());
</script>

<template>
  <TooltipProvider>
    <RouterView />
  </TooltipProvider>
  <Toaster theme="system" />
</template>
