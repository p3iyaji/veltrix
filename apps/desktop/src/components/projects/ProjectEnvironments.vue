<script setup lang="ts">
// Environments (UX S-11; E27-01, owner decisions 2026-12-29): a card per environment file with
// its kind, target and the server that target means on this computer, its domains, and
// whether the file is valid; deployments come with E29, so each says it isn't deployed yet.
// Add environment writes a new file (environment.save with no base), then offers to add its
// deployment stages to the pipeline draft (reviewed and saved in the Pipeline tab) and to
// commit the new file.
import type { EnvironmentListResult, ServerListResult } from "@veltrix/ipc-types";
import { EngineError } from "@veltrix/ipc-client";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRouter } from "vue-router";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import EnvironmentCompare from "@/components/projects/EnvironmentCompare.vue";
import { autoLayout } from "@/components/pipeline/layout";
import { draftFor, type Positions } from "@/components/pipeline/model";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { KINDS, kindLabel, type Kind } from "@/lib/environments";
import { toastError } from "@/lib/errors";

const props = defineProps<{ projectId: string }>();
const { t } = useI18n();
const router = useRouter();
const { announce } = useAnnouncer("environments");

type Env = EnvironmentListResult["environments"][number];
type Server = ServerListResult["servers"][number];

const envs = ref<Env[]>();
const servers = ref<Server[]>([]);
const error = ref<unknown>();
const meta = computed(() => ({ project_id: props.projectId }));

async function load() {
  try {
    const [l, s] = await Promise.all([
      engine.call("environment.list", {}, meta.value),
      engine.call("server.list", {}),
    ]);
    envs.value = l.environments;
    servers.value = s.servers;
    error.value = undefined;
  } catch (e) {
    error.value = e;
  }
}
watch(() => props.projectId, () => void load(), { immediate: true });

// ---- Compare (E27-04) ----
const comparing = ref(false);
const readable = computed(() => (envs.value ?? []).filter((e) => e.state === "present").map((e) => e.name));

// ---- Add ----
const adding = ref(false);
const form = ref<{ name: string; kind: Kind; target: string; other: string }>({ name: "", kind: "staging", target: "", other: "" });
const OTHER = "__other__";
const saving = ref(false);
const addError = ref<unknown>();
/** The environment just added: offers for the pipeline and a commit. */
const added = ref<{ name: string; kind: string; path: string }>();

function startAdding() {
  const taken = new Set(envs.value?.map((e) => e.name));
  const kind = (["staging", "production"] as const).find((k) => !taken.has(k)) ?? "testing";
  form.value = { name: taken.has(kind) ? "" : kind, kind, target: servers.value[0]?.label ?? OTHER, other: "" };
  addError.value = undefined;
  adding.value = true;
}

const target = computed(() =>
  form.value.kind === "local" ? "local" : form.value.target === OTHER ? form.value.other.trim() : form.value.target,
);

async function add() {
  saving.value = true;
  addError.value = undefined;
  const name = form.value.name.trim();
  const environment = { schema_version: 1, name, kind: form.value.kind, target: target.value, deploy: { method: "compose" } };
  try {
    const r = await engine.call("environment.save", { name, environment, base: null }, meta.value);
    adding.value = false;
    added.value = { name, kind: form.value.kind, path: r.written[0] ?? `.veltrix/environments/${name}.json` };
    staged.value = false;
    committed.value = false;
    announce(t("environments.add.added", { name }));
    await load();
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("environments.add.declined"));
    else addError.value = e;
  } finally {
    saving.value = false;
  }
}

// ---- After adding: the pipeline and a commit ----
const staged = ref(false);
const committed = ref(false);
async function addStages() {
  if (!added.value) return;
  const model = draftFor(props.projectId);
  try {
    if (!model.loaded.value) {
      const r = await engine.call("pipeline.get", {}, meta.value);
      model.load(r.pipeline, (r.layout?.nodes ?? null) as Positions | null, autoLayout);
    }
    const ids = model.addEnvironmentStages(added.value.name, added.value.kind);
    if (!ids) {
      toast.error(t("environments.add.noStages"));
      return;
    }
    staged.value = true;
    await router.push({ name: "project-pipeline", params: { projectId: props.projectId } });
  } catch (e) {
    toastError(e, t("environments.add.stagesFailed"));
  }
}

const committing = ref(false);
async function commit() {
  if (!added.value) return;
  committing.value = true;
  try {
    const r = await engine.call(
      "git.commit",
      { message: t("environments.add.commitMessage", { name: added.value.name }), paths: [added.value.path], generated: false },
      meta.value,
    );
    toast.success(r.sha ? t("environments.committed", { sha: r.sha.slice(0, 7) }) : t("environments.nothingToCommit"));
    committed.value = true;
  } catch (e) {
    toastError(e, t("environments.commitFailed"));
  } finally {
    committing.value = false;
  }
}

/** What a card says about the server its target means here. */
function serverLine(e: Env): string {
  if (e.local) return t("environments.thisComputer");
  if (!e.server) return t("environments.noServer", { target: e.target ?? "" });
  return t("environments.onServer", { label: e.server.label, host: e.server.host });
}
</script>

<template>
  <div
    class="flex flex-col gap-4"
    data-section="environments"
  >
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h2 class="text-base font-semibold">
        {{ t("environments.title") }}
      </h2>
      <div class="flex gap-2">
        <Button
          v-if="readable.length >= 2"
          size="sm"
          variant="outline"
          :aria-expanded="comparing"
          data-action="compare"
          @click="comparing = !comparing"
        >
          {{ t("environments.compare") }}
        </Button>
        <Button
          v-if="!adding"
          size="sm"
          data-action="add-environment"
          @click="startAdding"
        >
          {{ t("environments.add.button") }}
        </Button>
      </div>
    </div>
    <EnvironmentCompare
      v-if="comparing && readable.length >= 2"
      :project-id="projectId"
      :names="readable"
    />

    <ErrorExplanation
      v-if="error"
      :error="error"
    />

    <!-- Add -->
    <form
      v-if="adding"
      class="flex flex-col gap-3 rounded-lg border p-3"
      data-section="add-environment"
      @submit.prevent="add"
    >
      <h3 class="text-sm font-semibold">
        {{ t("environments.add.title") }}
      </h3>
      <div class="grid gap-3 sm:grid-cols-2">
        <label class="flex flex-col gap-1 text-sm">
          <span class="font-medium">{{ t("environments.add.kind") }}</span>
          <select
            v-model="form.kind"
            name="kind"
            class="h-9 rounded-md border bg-background px-2"
          >
            <option
              v-for="k in KINDS"
              :key="k"
              :value="k"
            >
              {{ kindLabel(k) }}
            </option>
          </select>
        </label>
        <label class="flex flex-col gap-1 text-sm">
          <span class="font-medium">{{ t("environments.add.name") }}</span>
          <Input
            v-model="form.name"
            name="name"
            required
            pattern="[a-z][a-z0-9\-]{0,62}"
          />
          <span class="text-xs text-muted-foreground">{{ t("environments.add.nameHelp") }}</span>
        </label>
        <label
          v-if="form.kind !== 'local'"
          class="flex flex-col gap-1 text-sm"
        >
          <span class="font-medium">{{ t("environments.add.target") }}</span>
          <select
            v-model="form.target"
            name="target"
            class="h-9 rounded-md border bg-background px-2"
          >
            <option
              v-for="s in servers"
              :key="s.server_id"
              :value="s.label"
            >
              {{ s.label }} ({{ s.host }})
            </option>
            <option :value="OTHER">
              {{ t("environments.add.otherTarget") }}
            </option>
          </select>
          <span class="text-xs text-muted-foreground">{{ t("environments.add.targetHelp") }}</span>
        </label>
        <label
          v-if="form.kind !== 'local' && form.target === OTHER"
          class="flex flex-col gap-1 text-sm"
        >
          <span class="font-medium">{{ t("environments.add.targetName") }}</span>
          <Input
            v-model="form.other"
            name="target_name"
            required
            pattern="[a-z][a-z0-9\-]{0,62}"
          />
        </label>
      </div>
      <ErrorExplanation
        v-if="addError"
        :error="addError"
      />
      <div class="flex gap-2">
        <Button
          type="submit"
          size="sm"
          :disabled="saving"
          data-action="save-environment"
        >
          {{ t("environments.add.save") }}
        </Button>
        <Button
          type="button"
          variant="outline"
          size="sm"
          data-action="cancel-add"
          @click="adding = false"
        >
          {{ t("confirm.cancel") }}
        </Button>
      </div>
    </form>

    <!-- Just added -->
    <div
      v-if="added"
      class="flex flex-col gap-2 rounded-lg border border-success p-3 text-sm"
      role="status"
      data-section="added"
    >
      <p>{{ t("environments.add.next", { name: added.name }) }}</p>
      <div class="flex flex-wrap gap-2">
        <Button
          v-if="added.kind !== 'local' && !staged"
          size="sm"
          data-action="add-stages"
          @click="addStages"
        >
          {{ added.kind === "production" ? t("environments.add.stagesProduction") : t("environments.add.stages") }}
        </Button>
        <Button
          v-if="!committed"
          size="sm"
          variant="outline"
          :disabled="committing"
          data-action="commit-environment"
          @click="commit"
        >
          {{ t("environments.add.commit") }}
        </Button>
      </div>
    </div>

    <p
      v-if="envs && !envs.length && !adding"
      class="text-sm text-muted-foreground"
      data-empty="environments"
    >
      {{ t("environments.empty") }}
    </p>

    <ul
      v-if="envs?.length"
      class="grid gap-3 sm:grid-cols-2"
      :aria-label="t('environments.title')"
    >
      <li
        v-for="e in envs"
        :key="e.name"
        class="flex flex-col gap-1 rounded-lg border p-3 text-sm"
        :data-environment="e.name"
      >
        <div class="flex items-baseline justify-between gap-2">
          <RouterLink
            :to="{ name: 'project-environment', params: { projectId, name: e.name } }"
            class="font-semibold underline-offset-2 hover:underline"
          >
            {{ e.name }}
          </RouterLink>
          <span class="text-xs text-muted-foreground">{{ kindLabel(e.kind) }}</span>
        </div>
        <p
          v-if="e.state === 'unreadable'"
          class="text-danger"
          data-unreadable
        >
          {{ t("environments.unreadable", { reason: e.reason ?? "" }) }}
        </p>
        <template v-else>
          <p
            :class="e.server || e.local ? '' : 'text-warning'"
            data-server
          >
            {{ serverLine(e) }}
            <span
              v-if="e.server?.ready === false"
              class="text-warning"
            > · {{ t("environments.notPrepared") }}</span>
          </p>
          <p
            v-if="e.domains.length"
            class="text-xs"
            data-domains
          >
            {{ e.domains.join(", ") }}
          </p>
          <p
            v-if="e.errors"
            class="text-xs text-danger"
            data-errors
          >
            {{ e.errors === 1 ? t("environments.errorsOne") : t("environments.errorsMany", { count: e.errors }) }}
          </p>
          <p class="text-xs text-muted-foreground">
            {{ t("environments.notDeployed") }}
          </p>
        </template>
      </li>
    </ul>
  </div>
</template>
