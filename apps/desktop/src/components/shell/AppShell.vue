<script setup lang="ts">
// The app shell (UX §4): top bar, sidebar, and the screen. The jobs drawer, notifications and
// command palette belong to the shell, so they work on every screen.
import { Search } from "@lucide/vue";
import { RouterLink } from "vue-router";
import { useShellStore } from "@/stores/shell";
import AppSidebar from "./AppSidebar.vue";
import CommandPalette from "./CommandPalette.vue";
import EngineIndicator from "./EngineIndicator.vue";
import JobsDrawer from "./JobsDrawer.vue";
import NotificationCentre from "./NotificationCentre.vue";

const shell = useShellStore();
const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform);

// Hash routing: a #main link would navigate, so the skip link moves focus itself.
function skipToContent() {
  document.getElementById("main")?.focus();
}
</script>

<template>
  <div class="flex h-screen flex-col overflow-hidden">
    <a
      href="#main"
      class="sr-only z-50 rounded-md bg-raised px-3 py-2 focus:not-sr-only focus:absolute focus:top-2 focus:left-2"
      @click.prevent="skipToContent"
    >Skip to content</a>
    <header class="flex h-14 shrink-0 items-center gap-4 border-b bg-sunken px-4">
      <RouterLink
        to="/"
        aria-label="VELTRIX home"
        class="w-48 font-heading text-lg font-bold tracking-[0.06em]"
      >
        VELTRIX
      </RouterLink>
      <button
        type="button"
        data-shell="palette"
        class="flex h-8 max-w-lg flex-1 items-center gap-2 rounded-md border bg-raised px-3 text-left text-fg-secondary hover:text-fg"
        @click="shell.paletteOpen = true"
      >
        <Search
          class="size-4 shrink-0"
          aria-hidden="true"
        />
        <span class="flex-1">Search or run a command…</span>
        <kbd class="rounded-xs border border-border-strong px-1.5 font-mono text-xs">{{ isMac ? "⌘K" : "Ctrl K" }}</kbd>
      </button>
      <div class="ml-auto flex items-center gap-2">
        <JobsDrawer />
        <NotificationCentre />
        <EngineIndicator />
      </div>
    </header>
    <div class="flex min-h-0 flex-1">
      <AppSidebar />
      <main
        id="main"
        tabindex="-1"
        class="min-w-0 flex-1 overflow-y-auto"
      >
        <slot />
      </main>
    </div>
    <CommandPalette />
  </div>
</template>
