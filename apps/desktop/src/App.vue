<script setup lang="ts">
// The app (E09-01, E09-04, E09-05): the shell around the current screen, and the stores that
// follow the engine, its jobs, notifications and settings for every screen. Until onboarding
// is finished, the app shows it instead (UX F-1).
import { onMounted, onUnmounted, watch } from "vue";
import { RouterView, useRoute, useRouter } from "vue-router";
import AppShell from "./components/shell/AppShell.vue";
import { Toaster } from "./components/ui/sonner";
import { currentTheme } from "./lib/theme";
import { TooltipProvider } from "./components/ui/tooltip";
import { useEngineStore } from "./stores/engine";
import { useJobsStore } from "./stores/jobs";
import { useNotificationsStore } from "./stores/notifications";
import { useSettingsStore } from "./stores/settings";

const engineStore = useEngineStore();
const jobs = useJobsStore();
const notifications = useNotificationsStore();
const settings = useSettingsStore();
const route = useRoute();
const router = useRouter();
onMounted(() => {
  jobs.start();
  notifications.start();
  settings.start();
  void engineStore.start();
});
watch(
  () => settings.needsOnboarding,
  (needed) => {
    if (needed && route.name !== "onboarding") void router.replace({ name: "onboarding" });
  },
  { immediate: true },
);
onUnmounted(() => engineStore.stopWatching());
</script>

<template>
  <TooltipProvider>
    <RouterView v-if="route.meta.bare" />
    <AppShell v-else>
      <RouterView />
    </AppShell>
  </TooltipProvider>
  <Toaster :theme="currentTheme" />
</template>
