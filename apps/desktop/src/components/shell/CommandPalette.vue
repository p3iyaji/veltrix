<script setup lang="ts">
// The command palette (UX §4), on ⌘K / Ctrl+K: go to any destination, or run a shell action.
// Projects, environments, runs and servers join as they arrive; actions keep the same
// confirmations as their buttons.
import { useEventListener } from "@vueuse/core";
import { storeToRefs } from "pinia";
import { useRouter } from "vue-router";
import { CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { DESTINATIONS } from "@/router";
import { useEngineStore } from "@/stores/engine";
import { useShellStore } from "@/stores/shell";

const shell = useShellStore();
const { paletteOpen: open } = storeToRefs(shell);
const engineStore = useEngineStore();
const { level } = storeToRefs(engineStore);
const router = useRouter();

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
    title="Command palette"
    description="Go somewhere or run an action"
  >
    <CommandInput placeholder="Search or run a command…" />
    <CommandList>
      <CommandEmpty>Nothing matches.</CommandEmpty>
      <CommandGroup heading="Go to">
        <CommandItem
          v-for="d in DESTINATIONS"
          :key="d.name"
          :value="`go ${d.title}`"
          @select="run(() => router.push(d.path))"
        >
          {{ d.title }}
        </CommandItem>
      </CommandGroup>
      <CommandGroup heading="Actions">
        <CommandItem
          value="show running jobs"
          @select="run(() => (shell.jobsOpen = true))"
        >
          Show running jobs
        </CommandItem>
        <CommandItem
          value="show notifications"
          @select="run(() => (shell.notificationsOpen = true))"
        >
          Show notifications
        </CommandItem>
        <CommandItem
          v-if="level === 'down'"
          value="restart the engine"
          @select="run(() => void engineStore.restart())"
        >
          Restart the engine
        </CommandItem>
      </CommandGroup>
    </CommandList>
  </CommandDialog>
</template>
