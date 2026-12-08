<script setup lang="ts">
// The app shell (UX §4): top bar, sidebar, and the screen. The jobs drawer, notifications and
// command palette belong to the shell, so they work on every screen.
import { Search } from "@lucide/vue";
import { onBeforeUnmount } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRouter } from "vue-router";
import { focusOnNavigation } from "@/lib/focus";
import { useShellStore } from "@/stores/shell";
import AppSidebar from "./AppSidebar.vue";
import CommandPalette from "./CommandPalette.vue";
import EngineIndicator from "./EngineIndicator.vue";
import JobsDrawer from "./JobsDrawer.vue";
import ManageWorkspaces from "./ManageWorkspaces.vue";
import NotificationCentre from "./NotificationCentre.vue";
import WorkspaceSwitcher from "./WorkspaceSwitcher.vue";

const shell = useShellStore();
const { t } = useI18n();
const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform);

// A new screen starts at its heading (E09-08).
const stop = focusOnNavigation(useRouter(), () => document.getElementById("main"));
onBeforeUnmount(stop);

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
    >{{ t("shell.skip") }}</a>
    <header class="flex h-14 shrink-0 items-center gap-4 border-b bg-sunken px-4">
      <RouterLink
        to="/"
        :aria-label="t('shell.homeLink')"
        class="w-48 font-heading text-lg font-bold tracking-[0.06em]"
      >
        {{ t("app.name") }}
      </RouterLink>
      <WorkspaceSwitcher />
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
        <span class="flex-1">{{ t("shell.search") }}</span>
        <kbd class="rounded-xs border border-border-strong px-1.5 font-mono text-xs">{{ isMac ? t("shell.shortcutMac") : t("shell.shortcutOther") }}</kbd>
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
    <ManageWorkspaces />
  </div>
</template>
