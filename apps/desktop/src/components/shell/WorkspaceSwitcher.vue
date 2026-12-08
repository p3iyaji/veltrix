<script setup lang="ts">
// The workspace switcher (UX §4 top bar; E11-01): the current workspace, the other active ones,
// and Manage workspaces… Hidden until the engine has answered (and outside the desktop app).
import { Check, ChevronDown, Settings2 } from "@lucide/vue";
import { storeToRefs } from "pinia";
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { toastError } from "@/lib/errors";
import { useShellStore } from "@/stores/shell";
import { useWorkspacesStore } from "@/stores/workspaces";

const { t } = useI18n();
const workspaces = useWorkspacesStore();
const { active, current } = storeToRefs(workspaces);
const shell = useShellStore();
const open = ref(false);

async function choose(id: string) {
  open.value = false;
  try {
    await workspaces.select(id);
  } catch (e) {
    toastError(e, t("workspaces.switchFailed"));
  }
}

function manage() {
  open.value = false;
  shell.workspacesOpen = true;
}
</script>

<template>
  <Popover
    v-if="current"
    v-model:open="open"
  >
    <PopoverTrigger as-child>
      <button
        type="button"
        data-shell="workspace"
        :aria-label="t('workspaces.switcherLabel', { name: current.name })"
        class="inline-flex h-8 max-w-56 items-center gap-2 rounded-md border bg-raised px-3 text-sm font-medium text-fg"
      >
        <span
          class="truncate"
          data-user-text
        >{{ current.name }}</span>
        <ChevronDown
          class="size-4 shrink-0 text-fg-secondary"
          aria-hidden="true"
        />
      </button>
    </PopoverTrigger>
    <PopoverContent
      align="start"
      class="flex w-64 flex-col gap-1 p-1"
    >
      <ul
        :aria-label="t('workspaces.listLabel')"
        class="flex flex-col"
      >
        <li
          v-for="w in active"
          :key="w.workspace_id"
        >
          <button
            type="button"
            :data-workspace="w.workspace_id"
            :aria-current="w.workspace_id === current.workspace_id ? 'true' : undefined"
            class="flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-sm hover:bg-selected"
            @click="choose(w.workspace_id)"
          >
            <Check
              :class="w.workspace_id === current.workspace_id ? 'visible' : 'invisible'"
              class="size-4 shrink-0"
              aria-hidden="true"
            />
            <span
              class="truncate"
              data-user-text
            >{{ w.name }}</span>
          </button>
        </li>
      </ul>
      <div class="border-t pt-1">
        <button
          type="button"
          data-workspace="manage"
          class="flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-sm hover:bg-selected"
          @click="manage"
        >
          <Settings2
            class="size-4 shrink-0"
            aria-hidden="true"
          />
          {{ t("workspaces.manage") }}
        </button>
      </div>
    </PopoverContent>
  </Popover>
</template>
