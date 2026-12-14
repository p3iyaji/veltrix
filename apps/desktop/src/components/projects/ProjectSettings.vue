<script setup lang="ts">
// Project settings (UX S-17; E11-04, owner decisions 2026-12-09): what works now (rename,
// move to another workspace, archive and restore) and, saying so plainly, what comes later:
// generated files with regenerate, eject and diff (templates, E15/E16), triggers and
// concurrency (pipelines, E20). The mode is in the project's header (W-3). Clear caches (Engine
// Spec §11.4; E18-03, owner decisions 2026-12-14) removes the project's package caches and the
// derived job images, after asking.
import type { Project } from "@veltrix/ipc-types";
import { storeToRefs } from "pinia";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import ConfirmBar from "@/components/veltrix/ConfirmBar.vue";
import { engine } from "@/ipc";
import { toastError } from "@/lib/errors";
import { useProjectsStore } from "@/stores/projects";
import { useWorkspacesStore } from "@/stores/workspaces";

const props = defineProps<{ project: Project }>();
const emit = defineEmits<{ changed: [] }>();

const { t } = useI18n();
const projects = useProjectsStore();
const { active: workspaces } = storeToRefs(useWorkspacesStore());

const busy = ref(false);
const name = ref(props.project.name);
const target = ref(props.project.workspace_id);
const confirming = ref(false);
const confirmingClear = ref(false);
watch(
  () => props.project,
  (p) => {
    name.value = p.name;
    target.value = p.workspace_id;
  },
);

const archived = computed(() => props.project.status === "archived");
const nameOk = computed(() => {
  const n = name.value.trim();
  return n.length > 0 && n.length <= 100 && n !== props.project.name;
});
const here = computed(() => workspaces.value.find((w) => w.workspace_id === props.project.workspace_id));

async function run(what: Parameters<typeof projects.change>[1], done: string, failed: string) {
  busy.value = true;
  try {
    await projects.change(props.project.project_id, what);
    toast.success(done);
    emit("changed");
    return true;
  } catch (e) {
    toastError(e, failed);
    return false;
  } finally {
    busy.value = false;
  }
}

async function rename() {
  if (!nameOk.value) return;
  await run({ rename: name.value }, t("projectSettings.renamed"), t("projectSettings.renameFailed"));
}

async function move() {
  const to = workspaces.value.find((w) => w.workspace_id === target.value);
  if (!to || to.workspace_id === props.project.workspace_id) return;
  await run({ move: to.workspace_id }, t("projectSettings.moved", { name: to.name }), t("projectSettings.moveFailed"));
}

async function archive() {
  if (await run("archive", t("projectSettings.archived"), t("projectSettings.archiveFailed"))) confirming.value = false;
}

async function clearCaches() {
  busy.value = true;
  try {
    const r = await engine.call("project.caches.clear", {}, { project_id: props.project.project_id });
    toast.success(t("projectSettings.caches.cleared", { volumes: r.volumes, images: r.images }));
    confirmingClear.value = false;
  } catch (e) {
    toastError(e, t("projectSettings.caches.failed"));
  } finally {
    busy.value = false;
  }
}

async function restore() {
  await run("restore", t("projectSettings.restored"), t("projectSettings.restoreFailed"));
}
</script>

<template>
  <div class="flex flex-col gap-8">
    <p
      v-if="archived"
      role="note"
      class="rounded-lg bg-info-bg px-4 py-3"
    >
      {{ t("projectSettings.archivedNote") }}
    </p>

    <section
      class="flex flex-col gap-3"
      aria-labelledby="settings-name"
    >
      <h2
        id="settings-name"
        class="text-lg"
      >
        {{ t("projectSettings.name") }}
      </h2>
      <form
        class="flex max-w-md items-center gap-2"
        @submit.prevent="rename"
      >
        <Input
          v-model="name"
          maxlength="100"
          :disabled="archived"
          :aria-label="t('projectSettings.name')"
          data-settings="name"
        />
        <Button
          type="submit"
          :disabled="busy || archived || !nameOk"
        >
          {{ t("projectSettings.rename") }}
        </Button>
      </form>
      <p class="text-sm text-fg-secondary">
        {{ t("projectSettings.nameHelp") }}
      </p>
    </section>

    <section
      class="flex flex-col gap-3"
      aria-labelledby="settings-workspace"
    >
      <h2
        id="settings-workspace"
        class="text-lg"
      >
        {{ t("projectSettings.workspace") }}
      </h2>
      <RadioGroup
        v-model="target"
        class="flex flex-col gap-2"
        aria-labelledby="settings-workspace"
        :disabled="archived"
      >
        <label
          v-for="w in workspaces"
          :key="w.workspace_id"
          :for="`settings-ws-${w.workspace_id}`"
          class="flex cursor-pointer items-center gap-3"
        >
          <RadioGroupItem
            :id="`settings-ws-${w.workspace_id}`"
            :value="w.workspace_id"
          />
          <span data-user-text>{{ w.name }}</span>
        </label>
      </RadioGroup>
      <div>
        <Button
          variant="outline"
          :disabled="busy || archived || target === project.workspace_id"
          data-action="move"
          @click="move"
        >
          {{ t("projectSettings.move") }}
        </Button>
      </div>
      <p
        v-if="!here && !archived"
        class="text-sm text-fg-secondary"
      >
        {{ t("projectSettings.workspaceGone") }}
      </p>
    </section>

    <section
      class="flex flex-col gap-2"
      aria-labelledby="settings-generated"
      data-section="generated"
    >
      <h2
        id="settings-generated"
        class="text-lg"
      >
        {{ t("projectSettings.generated.title") }}
      </h2>
      <p class="text-fg-secondary">
        {{ t("projectSettings.generated.none") }}
      </p>
    </section>

    <section
      class="flex flex-col gap-2"
      aria-labelledby="settings-triggers"
      data-section="triggers"
    >
      <h2
        id="settings-triggers"
        class="text-lg"
      >
        {{ t("projectSettings.triggers.title") }}
      </h2>
      <p class="text-fg-secondary">
        {{ t("projectSettings.triggers.none") }}
      </p>
    </section>

    <section
      class="flex flex-col gap-3"
      aria-labelledby="settings-caches"
      data-section="caches"
    >
      <h2
        id="settings-caches"
        class="text-lg"
      >
        {{ t("projectSettings.caches.title") }}
      </h2>
      <p class="text-fg-secondary">
        {{ t("projectSettings.caches.help") }}
      </p>
      <div v-if="!confirmingClear">
        <Button
          variant="outline"
          :disabled="busy"
          data-action="clear-caches"
          @click="confirmingClear = true"
        >
          {{ t("projectSettings.caches.clear") }}
        </Button>
      </div>
      <ConfirmBar
        v-else
        :message="t('projectSettings.caches.confirm')"
        :confirm-label="t('projectSettings.caches.clear')"
        :busy="busy"
        @confirm="clearCaches"
        @cancel="confirmingClear = false"
      />
    </section>

    <section
      class="flex flex-col gap-3 rounded-lg border border-danger/40 p-5"
      aria-labelledby="settings-danger"
    >
      <h2
        id="settings-danger"
        class="text-lg"
      >
        {{ t("projectSettings.danger") }}
      </h2>
      <template v-if="archived">
        <p class="text-fg-secondary">
          {{ t("projectSettings.restoreHelp") }}
        </p>
        <div>
          <Button
            :disabled="busy"
            data-action="restore"
            @click="restore"
          >
            {{ t("projectSettings.restore") }}
          </Button>
        </div>
      </template>
      <template v-else>
        <p class="text-fg-secondary">
          {{ t("projectSettings.archiveHelp") }}
        </p>
        <div v-if="!confirming">
          <Button
            variant="outline"
            :disabled="busy"
            data-action="archive"
            @click="confirming = true"
          >
            {{ t("projectSettings.archive") }}
          </Button>
        </div>
        <ConfirmBar
          v-else
          tone="danger"
          :message="t('projectSettings.archiveConfirm', { name: project.name })"
          :confirm-label="t('projectSettings.archive')"
          :busy="busy"
          @confirm="archive"
          @cancel="confirming = false"
        />
      </template>
    </section>
  </div>
</template>
