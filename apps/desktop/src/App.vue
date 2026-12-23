<script setup lang="ts">
// The app (E09-01, E09-04, E09-05): the shell around the current screen, and the stores that
// follow the engine, its jobs, notifications and settings for every screen. Until onboarding
// is finished, the app shows it instead (UX F-1). The root carries the mode in effect and its
// density (E09-07), for styles and for the `compact:` variant.
import { onMounted, onUnmounted, watch, watchEffect } from "vue";
import { RouterView, useRoute, useRouter } from "vue-router";
import LiveRegions from "./components/LiveRegions.vue";
import AppShell from "./components/shell/AppShell.vue";
import { Toaster } from "./components/ui/sonner";
import { currentTheme } from "./lib/theme";
import { TooltipProvider } from "./components/ui/tooltip";
import { useMode } from "./composables/useMode";
import { useApprovalsStore } from "./stores/approvals";
import { useEngineStore } from "./stores/engine";
import { useAttentionStore } from "./stores/attention";
import { useJobsStore } from "./stores/jobs";
import { useNotificationsStore } from "./stores/notifications";
import { useProjectsStore } from "./stores/projects";
import { useSettingsStore } from "./stores/settings";
import { useUpdatesStore } from "./stores/updates";
import { useWorkspacesStore } from "./stores/workspaces";

const engineStore = useEngineStore();
const jobs = useJobsStore();
const notifications = useNotificationsStore();
const settings = useSettingsStore();
const attention = useAttentionStore();
const updates = useUpdatesStore();
const workspaces = useWorkspacesStore();
const projects = useProjectsStore();
const approvals = useApprovalsStore();
const route = useRoute();
const router = useRouter();
onMounted(() => {
  jobs.start();
  notifications.start();
  settings.start();
  attention.start();
  updates.start();
  workspaces.start();
  projects.start();
  approvals.start();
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

const { mode } = useMode();
watchEffect(() => {
  const root = document.documentElement;
  root.dataset.mode = mode.value;
  root.dataset.density = mode.value === "advanced" ? "compact" : "comfortable";
});
</script>

<template>
  <TooltipProvider>
    <RouterView v-if="route.meta.bare" />
    <AppShell v-else>
      <RouterView />
    </AppShell>
  </TooltipProvider>
  <LiveRegions />
  <Toaster :theme="currentTheme" />
</template>
