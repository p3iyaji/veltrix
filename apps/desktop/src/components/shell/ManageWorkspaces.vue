<script setup lang="ts">
// Manage workspaces (E11-01; owner decisions 2026-12-08): create, rename, archive and restore.
// Archiving asks first, and isn't offered while a workspace has active projects or is the
// last active one: the engine refuses those too (WORKSPACE_NOT_EMPTY, WORKSPACE_LAST).
import type { Workspace } from "@veltrix/ipc-types";
import { storeToRefs } from "pinia";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import ConfirmBar from "@/components/veltrix/ConfirmBar.vue";
import { toastError } from "@/lib/errors";
import { useShellStore } from "@/stores/shell";
import { useWorkspacesStore } from "@/stores/workspaces";

const { t } = useI18n();
const shell = useShellStore();
const { workspacesOpen: open } = storeToRefs(shell);
const workspaces = useWorkspacesStore();
const { active, archived, current } = storeToRefs(workspaces);

const newName = ref("");
const busy = ref(false);
const editing = ref<string>();
const editName = ref("");
const archiving = ref<string>();

const nameOk = (n: string) => n.trim().length > 0 && n.trim().length <= 100;

async function run<T>(action: () => Promise<T>, failed: string): Promise<T | undefined> {
  busy.value = true;
  try {
    return await action();
  } catch (e) {
    toastError(e, failed);
    return undefined;
  } finally {
    busy.value = false;
  }
}

async function create() {
  if (!nameOk(newName.value)) return;
  const w = await run(() => workspaces.create(newName.value), t("workspaces.createFailed"));
  if (w) {
    toast.success(t("workspaces.created", { name: w.name }));
    newName.value = "";
  }
}

function startRename(w: Workspace) {
  archiving.value = undefined;
  editing.value = w.workspace_id;
  editName.value = w.name;
}

async function rename(w: Workspace) {
  if (!nameOk(editName.value)) return;
  if (await run(() => workspaces.rename(w.workspace_id, editName.value), t("workspaces.renameFailed"))) {
    editing.value = undefined;
  }
}

async function archive(w: Workspace) {
  if (await run(() => workspaces.archive(w.workspace_id), t("workspaces.archiveFailed"))) {
    archiving.value = undefined;
    toast.success(t("workspaces.archived", { name: w.name }));
  }
}

async function restore(w: Workspace) {
  if (await run(() => workspaces.restore(w.workspace_id), t("workspaces.restoreFailed"))) {
    toast.success(t("workspaces.restored", { name: w.name }));
  }
}

/** Why `w` can't be archived, if it can't. */
const blocked = computed(() => (w: Workspace) => {
  if (w.active_projects > 0) return t("workspaces.notEmpty", { count: w.active_projects });
  if (active.value.length <= 1) return t("workspaces.last");
  return undefined;
});
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="max-w-xl">
      <DialogHeader>
        <DialogTitle>{{ t("workspaces.manageTitle") }}</DialogTitle>
        <DialogDescription>{{ t("workspaces.manageDescription") }}</DialogDescription>
      </DialogHeader>

      <form
        class="flex items-end gap-2"
        :aria-label="t('workspaces.createLabel')"
        @submit.prevent="create"
      >
        <label class="flex flex-1 flex-col gap-1 text-sm">
          <span class="text-fg-secondary">{{ t("workspaces.newName") }}</span>
          <Input
            v-model="newName"
            maxlength="100"
            data-workspace="new-name"
          />
        </label>
        <Button
          type="submit"
          :disabled="busy || !nameOk(newName)"
        >
          {{ t("workspaces.create") }}
        </Button>
      </form>

      <section
        class="flex flex-col gap-2"
        aria-labelledby="workspaces-active"
      >
        <h3
          id="workspaces-active"
          class="text-md"
        >
          {{ t("workspaces.active") }}
        </h3>
        <ul class="flex flex-col divide-y divide-border rounded-lg border border-border">
          <li
            v-for="w in active"
            :key="w.workspace_id"
            :data-row="w.workspace_id"
            class="flex flex-col gap-2 px-4 py-3"
          >
            <form
              v-if="editing === w.workspace_id"
              class="flex items-center gap-2"
              @submit.prevent="rename(w)"
            >
              <Input
                v-model="editName"
                maxlength="100"
                :aria-label="t('workspaces.renameLabel', { name: w.name })"
                class="flex-1"
              />
              <Button
                type="submit"
                size="sm"
                :disabled="busy || !nameOk(editName)"
              >
                {{ t("workspaces.save") }}
              </Button>
              <Button
                type="button"
                size="sm"
                variant="ghost"
                @click="editing = undefined"
              >
                {{ t("confirm.cancel") }}
              </Button>
            </form>
            <div
              v-else
              class="flex flex-wrap items-center justify-between gap-2"
            >
              <div class="flex min-w-0 flex-col">
                <span class="truncate font-medium"><span data-user-text>{{ w.name }}</span><span
                  v-if="w.workspace_id === current?.workspace_id"
                  class="text-sm font-normal text-fg-secondary"
                >{{ t("workspaces.currentSuffix") }}</span></span>
                <span class="text-sm text-fg-secondary">{{ t("workspaces.projects", { count: w.active_projects }) }}</span>
              </div>
              <div class="flex gap-1">
                <Button
                  size="sm"
                  variant="ghost"
                  @click="startRename(w)"
                >
                  {{ t("workspaces.rename") }}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  :disabled="busy || !!blocked(w)"
                  :title="blocked(w)"
                  data-action="archive"
                  @click="archiving = w.workspace_id"
                >
                  {{ t("workspaces.archive") }}
                </Button>
              </div>
            </div>
            <p
              v-if="blocked(w) && editing !== w.workspace_id"
              class="text-sm text-fg-secondary"
            >
              {{ blocked(w) }}
            </p>
            <ConfirmBar
              v-if="archiving === w.workspace_id"
              :message="t('workspaces.archiveConfirm', { name: w.name })"
              :confirm-label="t('workspaces.archive')"
              :busy="busy"
              @confirm="archive(w)"
              @cancel="archiving = undefined"
            />
          </li>
        </ul>
      </section>

      <section
        v-if="archived.length"
        class="flex flex-col gap-2"
        aria-labelledby="workspaces-archived"
      >
        <h3
          id="workspaces-archived"
          class="text-md"
        >
          {{ t("workspaces.archivedTitle") }}
        </h3>
        <ul class="flex flex-col divide-y divide-border rounded-lg border border-border">
          <li
            v-for="w in archived"
            :key="w.workspace_id"
            :data-row="w.workspace_id"
            class="flex items-center justify-between gap-2 px-4 py-3"
          >
            <span
              class="truncate text-fg-secondary"
              data-user-text
            >{{ w.name }}</span>
            <Button
              size="sm"
              variant="outline"
              :disabled="busy"
              data-action="restore"
              @click="restore(w)"
            >
              {{ t("workspaces.restore") }}
            </Button>
          </li>
        </ul>
      </section>
    </DialogContent>
  </Dialog>
</template>
