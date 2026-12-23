<script setup lang="ts">
// The Git hooks behind a Git hook trigger (Engine Spec §13; E23-02, owner decisions
// 2026-12-23): each of the trigger's events with its hook's state in this computer's copy of
// the repository, and Install / Remove. Installing is a separate, explicit step (never on
// save). When a hook manager (Husky, lefthook, pre-commit, a shared hooks folder) owns the
// hooks, nothing is written: the line to add to its configuration is shown with Copy.
import type { GitHooksInstallInput, GitHooksStatusResult } from "@veltrix/ipc-types";
import { EngineError } from "@veltrix/ipc-client";
import { toast } from "vue-sonner";
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import { engine } from "@/ipc";

type Hook = GitHooksStatusResult["events"][number];

const props = defineProps<{
  projectId: string;
  /** The trigger's events. */
  events: string[];
}>();
const { t } = useI18n();

const status = ref<GitHooksStatusResult>();
const failed = ref<string>();
const busy = ref(false);

async function load() {
  try {
    status.value = await engine.call("git.hooks.status", {}, { project_id: props.projectId });
    failed.value = undefined;
  } catch (e) {
    failed.value = e instanceof EngineError ? e.message : String(e);
  }
}
onMounted(load);

const hooks = computed<Hook[]>(() => (status.value?.events ?? []).filter((h) => props.events.includes(h.event)));
const toInstall = computed(() => hooks.value.filter((h) => h.state === "not_installed").map((h) => h.event));
const toRemove = computed(() => hooks.value.filter((h) => h.state === "installed").map((h) => h.event));
/** The operations' input (a tuple of one to three events, from the schema's maxItems). */
type Events = GitHooksInstallInput["events"];

async function change(install: boolean) {
  const events = (install ? toInstall.value : toRemove.value) as unknown as Events;
  if (!events.length) return;
  busy.value = true;
  try {
    status.value = await engine.call(install ? "git.hooks.install" : "git.hooks.remove", { events }, { project_id: props.projectId });
    toast.success(install ? t("pipeline.hooks.installed") : t("pipeline.hooks.removed"));
  } catch (e) {
    toast.error(e instanceof EngineError ? e.message : String(e));
  } finally {
    busy.value = false;
  }
}

const STATE: Record<Hook["state"], string> = {
  get installed() { return t("pipeline.hooks.state.installed"); },
  get not_installed() { return t("pipeline.hooks.state.not_installed"); },
  get managed() { return t("pipeline.hooks.state.managed"); },
  get disabled() { return t("pipeline.hooks.state.disabled"); },
};
const MANAGER: Record<string, string> = {
  get husky() { return t("pipeline.hooks.manager.husky"); },
  get lefthook() { return t("pipeline.hooks.manager.lefthook"); },
  get "pre-commit"() { return t("pipeline.hooks.manager.preCommit"); },
  get hooks_path() { return t("pipeline.hooks.manager.hooksPath"); },
};
function managedBy(h: Hook): string {
  if (h.manager === "hooks_path") return t("pipeline.hooks.managedByPath", { path: h.hooks_path ?? "" });
  return t("pipeline.hooks.managedBy", { manager: MANAGER[h.manager ?? ""] ?? h.manager ?? "" });
}

async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    toast.success(t("common.copied"));
  } catch {
    toast.error(t("settings.diagnostics.copyFailed"));
  }
}
</script>

<template>
  <div
    class="flex flex-col gap-2 rounded-md bg-muted/40 p-2"
    data-section="git-hooks"
  >
    <p class="text-sm font-medium">
      {{ t("pipeline.hooks.title") }}
    </p>
    <p class="text-xs text-muted-foreground">
      {{ t("pipeline.hooks.help") }}
    </p>
    <p
      v-if="failed"
      class="text-sm text-danger"
      role="alert"
    >
      {{ failed }}
    </p>
    <template v-else-if="status">
      <ul class="flex flex-col gap-2">
        <li
          v-for="h in hooks"
          :key="h.event"
          class="flex flex-col gap-1"
          :data-hook="h.event"
          :data-state="h.state"
        >
          <span class="flex items-center justify-between gap-2 text-sm">
            <span class="font-mono">{{ h.event }}</span>
            <span :class="h.state === 'installed' ? 'text-success' : 'text-muted-foreground'">{{ STATE[h.state] }}</span>
          </span>
          <template v-if="h.state === 'managed'">
            <span class="text-xs text-muted-foreground">{{ managedBy(h) }}</span>
            <pre
              class="overflow-x-auto rounded bg-background p-2 font-mono text-xs"
              data-snippet
            >{{ h.snippet }}</pre>
            <Button
              variant="outline"
              size="sm"
              class="self-start"
              data-action="copy-snippet"
              @click="copy(h.snippet ?? '')"
            >
              {{ t("common.copy") }}
            </Button>
          </template>
          <span
            v-else-if="h.state === 'disabled'"
            class="text-xs text-muted-foreground"
          >{{ t("pipeline.hooks.disabledHelp") }}</span>
          <span
            v-else-if="h.state === 'installed' && h.other_content"
            class="text-xs text-muted-foreground"
          >{{ t("pipeline.hooks.keptHelp") }}</span>
        </li>
      </ul>
      <p
        v-if="!status.trusted"
        class="text-xs text-muted-foreground"
        data-untrusted
      >
        {{ t("pipeline.hooks.untrusted") }}
      </p>
      <div class="flex gap-2">
        <Button
          v-if="toInstall.length"
          size="sm"
          :disabled="busy || !status.trusted"
          data-action="install-hooks"
          @click="change(true)"
        >
          {{ t("pipeline.hooks.install") }}
        </Button>
        <Button
          v-if="toRemove.length"
          variant="outline"
          size="sm"
          :disabled="busy"
          data-action="remove-hooks"
          @click="change(false)"
        >
          {{ t("pipeline.hooks.remove") }}
        </Button>
      </div>
    </template>
  </div>
</template>
