<script setup lang="ts">
// The app (E09-01, E09-04): the shell around the current screen, and the stores that follow
// the engine, its jobs and notifications for every screen.
import { onMounted, onUnmounted } from "vue";
import { RouterView } from "vue-router";
import AppShell from "./components/shell/AppShell.vue";
import { Toaster } from "./components/ui/sonner";
import { TooltipProvider } from "./components/ui/tooltip";
import { useEngineStore } from "./stores/engine";
import { useJobsStore } from "./stores/jobs";
import { useNotificationsStore } from "./stores/notifications";

const engineStore = useEngineStore();
const jobs = useJobsStore();
const notifications = useNotificationsStore();
onMounted(() => {
  jobs.start();
  notifications.start();
  void engineStore.start();
});
onUnmounted(() => engineStore.stopWatching());
</script>

<template>
  <TooltipProvider>
    <AppShell>
      <RouterView />
    </AppShell>
  </TooltipProvider>
  <Toaster theme="system" />
</template>
