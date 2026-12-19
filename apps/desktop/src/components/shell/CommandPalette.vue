<script setup lang="ts">
// The command palette (UX §4), on ⌘K / Ctrl+K: go to any destination, or run a shell action.
// Projects, environments, runs and servers join as they arrive; actions keep the same
// confirmations as their buttons.
import { useEventListener } from "@vueuse/core";
import { storeToRefs } from "pinia";
import { useI18n } from "vue-i18n";
import { computed } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useRunPipeline } from "@/composables/useRunPipeline";
import { CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { DESTINATIONS } from "@/router";
import { useEngineStore } from "@/stores/engine";
import { useShellStore } from "@/stores/shell";

const shell = useShellStore();
const { paletteOpen: open } = storeToRefs(shell);
const engineStore = useEngineStore();
const { level } = storeToRefs(engineStore);
const router = useRouter();
const route = useRoute();
// On a project's pages: run its pipeline (E23-01).
const projectId = computed(() => (typeof route.params.projectId === "string" ? route.params.projectId : undefined));
const { startRun } = useRunPipeline();
async function runPipeline(id: string) {
  const n = await startRun(id);
  if (n !== undefined) await router.push({ name: "project-runs", params: { projectId: id } });
}
const { t } = useI18n();

useEventListener(window, "keydown", (e: KeyboardEvent) => {
  if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "k") {
    e.preventDefault();
    open.value = !open.value;
  }
});

function run(action: () => void) {
  open.value = false;
  action();
}
</script>

<template>
  <CommandDialog
    v-model:open="open"
    :title="t('shell.palette.title')"
    :description="t('shell.palette.description')"
  >
    <CommandInput :placeholder="t('shell.search')" />
    <CommandList>
      <CommandEmpty>{{ t("shell.palette.empty") }}</CommandEmpty>
      <CommandGroup :heading="t('shell.palette.goTo')">
        <CommandItem
          v-for="d in DESTINATIONS"
          :key="d.name"
          :value="`go ${d.title}`"
          @select="run(() => router.push(d.path))"
        >
          {{ d.title }}
        </CommandItem>
      </CommandGroup>
      <CommandGroup :heading="t('shell.palette.actions')">
        <CommandItem
          v-if="projectId"
          value="run the pipeline"
          @select="run(() => void runPipeline(projectId!))"
        >
          {{ t("shell.palette.runPipeline") }}
        </CommandItem>
        <CommandItem
          value="show running jobs"
          @select="run(() => (shell.jobsOpen = true))"
        >
          {{ t("shell.palette.showJobs") }}
        </CommandItem>
        <CommandItem
          value="show notifications"
          @select="run(() => (shell.notificationsOpen = true))"
        >
          {{ t("shell.palette.showNotifications") }}
        </CommandItem>
        <CommandItem
          v-if="level === 'down'"
          value="restart the engine"
          @select="run(() => void engineStore.restart())"
        >
          {{ t("shell.palette.restartEngine") }}
        </CommandItem>
      </CommandGroup>
    </CommandList>
  </CommandDialog>
</template>
