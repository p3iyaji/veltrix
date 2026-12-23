<script setup lang="ts">
// The global destinations (UX §4). Collapsible to icons; the choice is remembered. Approvals
// shows how many decisions are waiting (E24-02). Recent and pinned projects arrive with E07.
import { Activity, FolderKanban, House, PanelLeftClose, PanelLeftOpen, Server, Settings, ShieldCheck } from "@lucide/vue";
import { storeToRefs } from "pinia";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { DESTINATIONS } from "@/router";
import { useApprovalsStore } from "@/stores/approvals";
import { useShellStore } from "@/stores/shell";

const icons = { home: House, projects: FolderKanban, servers: Server, approvals: ShieldCheck, activity: Activity, settings: Settings };
const { sidebarCollapsed: collapsed } = storeToRefs(useShellStore());
const { count: waiting } = storeToRefs(useApprovalsStore());
const { t } = useI18n();
const top = DESTINATIONS.filter((d) => d.name !== "settings");
const bottom = DESTINATIONS.filter((d) => d.name === "settings");
</script>

<template>
  <nav
    :aria-label="t('shell.sidebar.label')"
    :class="collapsed ? 'w-14 px-2' : 'w-56 px-3'"
    class="flex shrink-0 flex-col gap-1 border-r bg-sunken py-4 transition-[width]"
  >
    <template
      v-for="group in [top, bottom]"
      :key="group[0]!.name"
    >
      <div
        :class="{ 'mt-auto': group === bottom }"
        class="flex flex-col gap-1"
      >
        <Tooltip
          v-for="d in group"
          :key="d.name"
          :disabled="!collapsed"
        >
          <TooltipTrigger as-child>
            <RouterLink
              v-slot="{ href, navigate, isActive, isExactActive }"
              :to="d.path"
              custom
            >
              <a
                :href="href"
                :data-destination="d.name"
                :aria-current="isExactActive ? 'page' : undefined"
                :class="isActive ? 'bg-selected font-semibold text-fg' : 'text-fg-secondary hover:bg-selected hover:text-fg'"
                class="flex h-9 items-center gap-3 rounded-md px-2.5 compact:h-8"
                @click="navigate"
              >
                <component
                  :is="icons[d.name]"
                  class="size-4 shrink-0"
                  aria-hidden="true"
                />
                <span :class="{ 'sr-only': collapsed }">{{ d.title }}</span>
                <span
                  v-if="d.name === 'approvals' && waiting"
                  :class="collapsed ? 'absolute ml-3 -mt-4 min-w-4 px-1 text-[10px]' : 'ml-auto px-1.5 text-xs'"
                  class="rounded-full bg-warning-bg font-medium text-warning tabular-nums"
                  data-approvals-badge
                >
                  <span aria-hidden="true">{{ waiting }}</span>
                  <span class="sr-only">{{ t("approvals.badge", { count: waiting }) }}</span>
                </span>
              </a>
            </RouterLink>
          </TooltipTrigger>
          <TooltipContent side="right">
            {{ d.title }}
          </TooltipContent>
        </Tooltip>
      </div>
    </template>
    <button
      type="button"
      :aria-label="collapsed ? t('shell.sidebar.expand') : t('shell.sidebar.collapse')"
      :aria-expanded="!collapsed"
      class="mt-2 flex h-9 compact:h-8 items-center gap-3 rounded-md px-2.5 text-fg-secondary hover:bg-selected hover:text-fg"
      @click="collapsed = !collapsed"
    >
      <component
        :is="collapsed ? PanelLeftOpen : PanelLeftClose"
        class="size-4 shrink-0"
        aria-hidden="true"
      />
      <span
        v-if="!collapsed"
        class="text-sm"
      >{{ t("shell.sidebar.collapseShort") }}</span>
    </button>
  </nav>
</template>
