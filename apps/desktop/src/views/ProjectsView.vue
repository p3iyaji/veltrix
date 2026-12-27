<script setup lang="ts">
// Projects (UX S-03, S-04; E11-02, owner decisions 2026-12-09): the current workspace's
// projects, and adding one from a folder. The folder is chosen in the system folder picker,
// which the core shows. A folder in no Git repository can have Git initialised; a repository
// whose Git configuration can run programs asks for trust (TrustPrompt). Stack and
// environments are filled in by discovery (E14); until then they say so. Archived projects are
// listed on request, with Restore (E11-04) and Delete (owner decisions 2026-12-26): deleting asks
// for the project's name, and never changes its folder.
import type { Project } from "@veltrix/ipc-types";
import { EngineError } from "@veltrix/ipc-client";
import { FolderOpen, ShieldAlert } from "@lucide/vue";
import { storeToRefs } from "pinia";
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import TrustPrompt from "@/components/projects/TrustPrompt.vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { engine } from "@/ipc";
import { toastError } from "@/lib/errors";
import { useEngineStore } from "@/stores/engine";
import { useProjectsStore, type TrustInspection } from "@/stores/projects";

const { t } = useI18n();
const engineStore = useEngineStore();
const store = useProjectsStore();
const { projects, loaded, showArchived } = storeToRefs(store);

const busy = ref(false);
/** A chosen folder that isn't in a Git repository, waiting for *Initialise Git*. */
const notInRepo = ref<string>();
/** The repository whose trust the user is asked about. */
const asking = ref<TrustInspection>();
/** The archived project the user is deleting, and the name they've typed to confirm. */
const deleting = ref<Project>();
const typed = ref("");

async function add(path: string, initGit = false) {
  busy.value = true;
  try {
    const { project, trust } = await store.add(path, initGit);
    notInRepo.value = undefined;
    toast.success(t("projects.added", { name: project.name }));
    if (trust.trust === "undecided") asking.value = trust;
  } catch (e) {
    if (e instanceof EngineError && e.code === "PROJECT_NOT_IN_REPOSITORY") notInRepo.value = path;
    else toastError(e, t("projects.addFailed"));
  } finally {
    busy.value = false;
  }
}

async function chooseFolder() {
  let path: string | null;
  try {
    path = await engine.pickFolder();
  } catch (e) {
    toastError(e, t("projects.addFailed"));
    return;
  }
  if (path) await add(path);
}

/** Asks again about an untrusted project's repository, as its configuration is now. */
async function reviewTrust(p: Project) {
  try {
    const inspection = await store.inspect(p.repository);
    if (inspection.trust === "undecided" || inspection.trust === "declined") asking.value = inspection;
    else await store.load();
  } catch (e) {
    toastError(e, t("projects.trust.failed"));
  }
}

async function restore(p: Project) {
  busy.value = true;
  try {
    await store.change(p.project_id, "restore");
    toast.success(t("projectSettings.restored"));
  } catch (e) {
    toastError(e, t("projectSettings.restoreFailed"));
  } finally {
    busy.value = false;
  }
}

function askDelete(p: Project) {
  typed.value = "";
  deleting.value = p;
}

async function remove() {
  const p = deleting.value;
  if (!p || typed.value !== p.name) return;
  busy.value = true;
  try {
    await store.remove(p.project_id, typed.value);
    deleting.value = undefined;
    toast.success(t("projects.delete.deleted", { name: p.name }));
  } catch (e) {
    toastError(e, t("projects.delete.failed"));
  } finally {
    busy.value = false;
  }
}

function trustDone(decision: "trust" | "decline" | undefined) {
  if (decision === "trust") toast.success(t("projects.trust.trusted"));
  asking.value = undefined;
}
</script>

<template>
  <div class="flex max-w-5xl flex-col gap-6 p-10">
    <div class="flex flex-wrap items-start justify-between gap-4">
      <div class="flex flex-col gap-1">
        <h1 class="text-2xl">
          {{ t("nav.projects.title") }}
        </h1>
        <p class="text-fg-secondary">
          {{ t("projects.purpose") }}
        </p>
      </div>
      <Button
        v-if="engineStore.status.state === 'connected'"
        :disabled="busy"
        data-action="add-project"
        @click="chooseFolder"
      >
        <FolderOpen aria-hidden="true" />
        {{ t("projects.add") }}
      </Button>
    </div>

    <p
      v-if="engineStore.level === 'outside'"
      role="note"
      class="rounded-lg bg-info-bg px-4 py-3"
    >
      {{ t("activity.outside") }}
    </p>
    <p
      v-else-if="engineStore.status.state !== 'connected'"
      role="status"
      class="text-fg-secondary"
    >
      {{ t("settings.page.waiting") }}
    </p>
    <template v-else-if="loaded">
      <div class="flex items-center gap-3">
        <Switch
          id="show-archived"
          v-model="showArchived"
          data-projects="show-archived"
        />
        <label
          for="show-archived"
          class="text-sm"
        >{{ t("projects.showArchived") }}</label>
      </div>
      <div
        v-if="projects.length === 0"
        class="flex flex-col items-start gap-2 rounded-lg border border-dashed border-border p-8"
        data-empty
      >
        <h2 class="text-lg">
          {{ t("projects.empty.title") }}
        </h2>
        <p class="max-w-prose text-fg-secondary">
          {{ t("projects.empty.body") }}
        </p>
      </div>
      <ul
        v-else
        class="flex flex-col divide-y divide-border rounded-lg border border-border"
        :aria-label="t('projects.listLabel')"
      >
        <li
          v-for="p in projects"
          :key="p.project_id"
          :data-project="p.project_id"
          class="flex flex-col gap-2 px-5 py-4"
        >
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex min-w-0 items-center gap-2">
              <RouterLink
                :to="{ name: 'project', params: { projectId: p.project_id } }"
                class="truncate text-md font-medium underline-offset-4 hover:underline"
                data-user-text
              >{{ p.name }}</RouterLink>
              <span
                v-if="p.git_trust === 'untrusted'"
                class="inline-flex items-center gap-1 rounded-full bg-warning-bg px-2 py-0.5 text-sm text-warning"
                data-badge="untrusted"
              >
                <ShieldAlert
                  class="size-3.5"
                  aria-hidden="true"
                />
                {{ t("projects.untrusted") }}
              </span>
              <span
                v-if="p.status === 'archived'"
                class="rounded-full bg-neutral-bg px-2 py-0.5 text-sm text-neutral"
                data-badge="archived"
              >{{ t("projects.archived") }}</span>
            </div>
            <div
              v-if="p.status === 'archived'"
              class="flex gap-2"
            >
              <Button
                size="sm"
                variant="outline"
                :disabled="busy"
                data-action="restore"
                @click="restore(p)"
              >
                {{ t("projects.restore") }}
              </Button>
              <Button
                size="sm"
                variant="destructive"
                :disabled="busy"
                data-action="delete"
                @click="askDelete(p)"
              >
                {{ t("projects.delete.action") }}
              </Button>
            </div>
            <Button
              v-else-if="p.git_trust === 'untrusted'"
              size="sm"
              variant="ghost"
              data-action="review-trust"
              @click="reviewTrust(p)"
            >
              {{ t("projects.trust.review") }}
            </Button>
          </div>
          <span class="truncate font-mono text-sm text-fg-secondary">{{ p.path }}</span>
          <dl class="flex flex-wrap gap-x-8 gap-y-1 text-sm">
            <div class="flex gap-2">
              <dt class="text-fg-secondary">
                {{ t("projects.stack") }}
              </dt>
              <dd data-stack>
                <span
                  v-if="p.stack.framework || p.stack.language"
                  class="font-mono"
                >{{ p.stack.framework ?? p.stack.language }}</span>
                <span v-else>{{ t("projects.notAnalysed") }}</span>
              </dd>
            </div>
            <div class="flex gap-2">
              <dt class="text-fg-secondary">
                {{ t("projects.environments") }}
              </dt>
              <dd data-environments>
                <span
                  v-if="p.environments.length"
                  class="font-mono"
                >{{ p.environments.map((e) => e.name).join(" · ") }}</span>
                <span v-else>{{ t("projects.noEnvironments") }}</span>
              </dd>
            </div>
          </dl>
        </li>
      </ul>
    </template>

    <Dialog
      :open="notInRepo !== undefined"
      @update:open="(v: boolean) => { if (!v && !busy) notInRepo = undefined; }"
    >
      <DialogContent data-not-in-repo>
        <DialogHeader>
          <DialogTitle>{{ t("projects.notInRepo.title") }}</DialogTitle>
          <DialogDescription>{{ t("projects.notInRepo.description") }}</DialogDescription>
        </DialogHeader>
        <p class="truncate font-mono text-sm">
          {{ notInRepo }}
        </p>
        <DialogFooter>
          <Button
            variant="outline"
            :disabled="busy"
            @click="notInRepo = undefined"
          >
            {{ t("confirm.cancel") }}
          </Button>
          <Button
            :disabled="busy"
            data-action="init-git"
            @click="add(notInRepo!, true)"
          >
            {{ t("projects.notInRepo.init") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>

    <Dialog
      :open="deleting !== undefined"
      @update:open="(v: boolean) => { if (!v && !busy) deleting = undefined; }"
    >
      <DialogContent data-delete-project>
        <DialogHeader>
          <DialogTitle>{{ t("projects.delete.title", { name: deleting?.name ?? "" }) }}</DialogTitle>
          <DialogDescription>{{ t("projects.delete.body") }}</DialogDescription>
        </DialogHeader>
        <p class="text-sm text-fg-secondary">
          {{ t("projects.delete.folder") }}
        </p>
        <p class="truncate font-mono text-sm">
          {{ deleting?.path }}
        </p>
        <form
          class="flex flex-col gap-2"
          @submit.prevent="remove"
        >
          <label
            for="delete-confirm-name"
            class="text-sm"
          >{{ t("projects.delete.label") }}</label>
          <Input
            id="delete-confirm-name"
            v-model="typed"
            autocomplete="off"
            spellcheck="false"
            data-delete-name
          />
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              :disabled="busy"
              @click="deleting = undefined"
            >
              {{ t("confirm.cancel") }}
            </Button>
            <Button
              type="submit"
              variant="destructive"
              :disabled="busy || typed !== deleting?.name"
              data-action="confirm-delete"
            >
              {{ t("projects.delete.confirm") }}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>

    <TrustPrompt
      :inspection="asking"
      @done="trustDone"
    />
  </div>
</template>
