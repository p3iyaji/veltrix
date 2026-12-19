<script setup lang="ts">
// The stage inspector (UX S-08; E21-03, owner decisions 2026-12-18): a form for every field the
// stage's type has (pipeline.schema.json), grouped: Basics, What it runs, the type's own,
// Conditions, Retry and resources, Artefacts and reports, Services. Each change is one undo
// step through the model; an empty value leaves the field out of the file. Renaming updates
// every reference; changing the type keeps the fields the new type has. Each field shows the
// findings from checking the draft (pipeline.validate), matched by JSON pointer.
import type { PipelineValidateResult } from "@veltrix/ipc-types";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import CheckField from "./fields/CheckField.vue";
import ListField from "./fields/ListField.vue";
import MapField from "./fields/MapField.vue";
import FieldProblems from "./fields/FieldProblems.vue";
import SelectField from "./fields/SelectField.vue";
import TextField from "./fields/TextField.vue";
import { FIELDS, STAGE_TYPES, type Message, type PipelineModel } from "./model";

type Finding = PipelineValidateResult["findings"][number];

const props = defineProps<{
  model: PipelineModel;
  stageId: string;
  findings: Finding[];
  typeLabel: (type: string) => string;
}>();
const emit = defineEmits<{ refused: [why: Message]; renamed: [id: string]; close: [] }>();
const { t } = useI18n();

const stage = computed(() => props.model.byId.value.get(props.stageId));
const raw = computed<Record<string, unknown>>(() => stage.value?.raw ?? {});
const type = computed(() => stage.value?.type ?? "");
const has = (field: string) => (FIELDS[type.value] ?? []).includes(field);
const container = computed(() => has("image"));

/** The stage's place in pipeline.json, for its findings' pointers. */
const index = computed(() => {
  const list = props.model.pipeline.value?.stages;
  return Array.isArray(list) ? list.findIndex((s) => (s as { id?: unknown })?.id === props.stageId) : -1;
});
const base = computed(() => `/stages/${index.value}`);

/** The findings at `path` in this stage, or under it. */
function at(...path: string[]): Finding[] {
  const p = `${base.value}/${path.join("/")}`;
  return props.findings.filter((f) => f.pointer === p || f.pointer.startsWith(`${p}/`));
}
/** This stage's findings no field shows. */
const unplaced = computed(() => {
  const shown = new Set([
    "id", "type", "name", "description", "timeout", "allow_failure", "depends_on", "image", "commands", "workdir",
    "network", "env", "secrets", "cache", "output", "level", "targets", "dockerfile", "context", "target",
    "build_secrets", "sbom", "environment", "release_from", "approval", "when", "retry", "resources",
    "artifacts", "reports", "services",
  ]);
  return props.findings.filter((f) => {
    if (f.pointer !== base.value && !f.pointer.startsWith(`${base.value}/`)) return false;
    const field = f.pointer.slice(base.value.length + 1).split("/")[0] ?? "";
    return !shown.has(field) || !has(field);
  });
});

function get(...path: string[]): unknown {
  let v: unknown = raw.value;
  for (const k of path) v = v && typeof v === "object" ? (v as Record<string, unknown>)[k] : undefined;
  return v;
}
const envValue = computed(() => (raw.value.env && typeof raw.value.env === "object" ? (raw.value.env as Record<string, unknown>) : undefined));
const strings = (v: unknown) => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);
const set = (path: string[], value: unknown) => props.model.setField(props.stageId, path, value);
const fid = (name: string) => `stage-field-${name}`;

/** A number from a text field, or the text when it isn't one (the check then says so). */
function num(v: string | undefined): number | string | undefined {
  if (v === undefined) return undefined;
  const n = Number(v);
  return Number.isFinite(n) ? n : v;
}

// ---- Identity ----

function rename(to: string | undefined) {
  if (!to) return;
  const why = props.model.renameStage(props.stageId, to);
  if (why) emit("refused", why);
  else emit("renamed", to);
}
function retype(to: string | undefined) {
  if (to) props.model.changeType(props.stageId, to);
}
const typeOptions = computed(() => STAGE_TYPES.map((v) => ({ value: v, label: props.typeLabel(v) })));

// ---- Secrets: names as environment variables, or mounted as files ----

const secretEnv = computed(() =>
  (Array.isArray(raw.value.secrets) ? raw.value.secrets : []).flatMap((s) =>
    typeof s === "string" ? [s] : s && typeof s === "object" && (s as { as?: string }).as !== "file" ? [String((s as { name?: string }).name ?? "")] : [],
  ),
);
const secretFiles = computed(() =>
  (Array.isArray(raw.value.secrets) ? raw.value.secrets : []).flatMap((s) =>
    s && typeof s === "object" && (s as { as?: string }).as === "file" ? [String((s as { name?: string }).name ?? "")] : [],
  ),
);
function setSecrets(env: string[], files: string[]) {
  set(["secrets"], [...env, ...files.map((name) => ({ name, as: "file" }))]);
}

// ---- Artefacts ----

const producesWorkspace = computed(() => Array.isArray(get("artifacts", "produces")) && (get("artifacts", "produces") as unknown[]).includes("workspace"));
const named = computed<Record<string, string>>(() =>
  Object.fromEntries(
    (Array.isArray(get("artifacts", "produces")) ? (get("artifacts", "produces") as unknown[]) : [])
      .filter((p): p is { name: string; path: string } => !!p && typeof p === "object")
      .map((p) => [p.name, p.path]),
  ),
);
function setProduces(workspace: boolean, items: Record<string, string>) {
  const list: unknown[] = workspace ? ["workspace"] : [];
  for (const [name, path] of Object.entries(items)) list.push({ name, path });
  set(["artifacts", "produces"], list);
}

// ---- Services ----

type Service = { name?: string; image?: string; env?: Record<string, unknown> };
const services = computed<Service[]>(() => (Array.isArray(raw.value.services) ? (raw.value.services as Service[]) : []));
function setService(i: number, patch: Partial<Service>) {
  const next = services.value.map((s, j) => {
    if (j !== i) return s;
    const out: Service = { ...s, ...patch };
    for (const k of Object.keys(out) as (keyof Service)[]) {
      const v = out[k];
      if (v === undefined || (typeof v === "object" && !Object.keys(v).length)) delete out[k];
    }
    return out;
  });
  set(["services"], next);
}
function addService() {
  const taken = new Set(services.value.map((s) => s.name));
  let n = 1;
  while (taken.has(`service-${n}`)) n++;
  set(["services"], [...services.value, { name: `service-${n}`, image: "" }]);
}
function removeService(i: number) {
  set(["services"], services.value.filter((_, j) => j !== i));
}

// ---- What it runs after ----

const pick = ref("");
const candidates = computed(() => props.model.ordered.value.filter((s) => !props.model.cannotConnect(s.id, props.stageId)));
function addDependency() {
  if (!pick.value) return;
  const why = props.model.connect(pick.value, props.stageId);
  if (why) emit("refused", why);
  pick.value = "";
}
const nameOf = (id: string) => props.model.byId.value.get(id)?.name ?? id;

const builds = computed(() =>
  props.model.ordered.value.filter((s) => s.type === "image_build" || s.type === "static_build").map((s) => ({ value: s.id, label: s.name })),
);

const EVENTS = ["manual", "git_poll", "git_hook", "schedule"] as const;
function setEvent(event: string, on: boolean) {
  const now = strings(get("when", "events")).filter((e) => e !== event);
  set(["when", "events"], on ? [...now, event].sort((a, b) => EVENTS.indexOf(a as never) - EVENTS.indexOf(b as never)) : now);
}

const NETWORK = computed(() => [
  { value: "none", label: t("pipeline.options.network.none") },
  { value: "internal", label: t("pipeline.options.network.internal") },
  { value: "egress", label: t("pipeline.options.network.egress") },
]);
const STATUS = computed(() => [
  { value: "on_failure", label: t("pipeline.options.status.on_failure") },
  { value: "always", label: t("pipeline.options.status.always") },
]);
const EVENT_LABELS: Record<string, string> = {
  get manual() { return t("pipeline.options.events.manual"); },
  get git_poll() { return t("pipeline.options.events.git_poll"); },
  get git_hook() { return t("pipeline.options.events.git_hook"); },
  get schedule() { return t("pipeline.options.events.schedule"); },
};
const RETRY_ON = computed(() => [
  { value: "failure", label: t("pipeline.options.retryOn.failure") },
  { value: "infrastructure", label: t("pipeline.options.retryOn.infrastructure") },
]);
const RETRY_MAX = [0, 1, 2, 3].map((n) => ({ value: String(n), label: String(n) }));
const LEVELS = computed(() => [
  { value: "1", label: t("pipeline.options.level.one") },
  { value: "2", label: t("pipeline.options.level.two") },
]);
const SELF = computed(() => [
  { value: "allowed", label: t("pipeline.options.selfApproval.allowed") },
  { value: "forbidden", label: t("pipeline.options.selfApproval.forbidden") },
]);
</script>

<template>
  <aside
    v-if="stage"
    class="flex w-96 flex-col gap-4 overflow-y-auto rounded-lg border border-border p-4"
    aria-labelledby="pipeline-inspector"
    data-section="inspector"
  >
    <div class="flex items-start justify-between gap-2">
      <h2
        id="pipeline-inspector"
        class="text-md font-medium"
      >
        {{ stage.name }}
      </h2>
      <Button
        variant="ghost"
        size="sm"
        data-action="close-inspector"
        @click="emit('close')"
      >
        {{ t("pipeline.inspector.close") }}
      </Button>
    </div>
    <FieldProblems
      id="stage-unplaced"
      :problems="unplaced"
    />

    <!-- Basics -->
    <section
      class="flex flex-col gap-3"
      data-group="basics"
      aria-labelledby="group-basics"
    >
      <h3
        id="group-basics"
        class="text-sm font-semibold"
      >
        {{ t("pipeline.groups.basics") }}
      </h3>
      <TextField
        :id="fid('id')"
        :label="t('pipeline.fields.id.label')"
        :help="t('pipeline.fields.id.help')"
        :value="stage.id"
        monospace
        :problems="at('id')"
        @change="rename"
      />
      <SelectField
        :id="fid('type')"
        :label="t('pipeline.fields.type.label')"
        :help="t('pipeline.fields.type.help')"
        :value="type"
        :options="typeOptions"
        :problems="at('type')"
        @change="retype"
      />
      <TextField
        :id="fid('name')"
        :label="t('pipeline.fields.name.label')"
        :help="t('pipeline.fields.name.help')"
        :value="raw.name"
        :problems="at('name')"
        @change="(v) => set(['name'], v)"
      />
      <TextField
        :id="fid('description')"
        :label="t('pipeline.fields.description.label')"
        :value="raw.description"
        multiline
        :problems="at('description')"
        @change="(v) => set(['description'], v)"
      />
      <TextField
        :id="fid('timeout')"
        :label="t('pipeline.fields.timeout.label')"
        :help="t('pipeline.fields.timeout.help')"
        :value="raw.timeout"
        :placeholder="t('pipeline.examples.timeout')"
        :problems="at('timeout')"
        @change="(v) => set(['timeout'], v)"
      />
      <fieldset
        class="flex flex-col gap-1"
        :data-field="fid('depends-on')"
      >
        <legend class="text-sm font-medium">
          {{ t("pipeline.inspector.after") }}
        </legend>
        <p
          v-if="!stage.dependsOn.length"
          class="text-sm"
        >
          {{ t("pipeline.inspector.first") }}
        </p>
        <ul
          v-else
          class="flex flex-col gap-1"
        >
          <li
            v-for="d in stage.dependsOn"
            :key="d"
            class="flex items-center justify-between gap-2 text-sm"
            :data-inspector-dependency="d"
          >
            {{ nameOf(d) }}
            <Button
              variant="ghost"
              size="sm"
              :aria-label="t('pipeline.list.removeDependency', { stage: stage.name, dependency: nameOf(d) })"
              data-action="inspector-remove-dependency"
              @click="model.disconnect(d, stage.id)"
            >
              {{ t("pipeline.inspector.remove") }}
            </Button>
          </li>
        </ul>
        <div class="flex items-center gap-2">
          <label
            for="pipeline-inspector-pick"
            class="sr-only"
          >{{ t("pipeline.list.pickLabel", { stage: stage.name }) }}</label>
          <select
            id="pipeline-inspector-pick"
            v-model="pick"
            class="min-w-0 flex-1 rounded border border-border bg-surface px-1 py-0.5 text-sm"
            data-inspector-picker
          >
            <option
              value=""
              disabled
            >
              {{ t("pipeline.list.pickPlaceholder") }}
            </option>
            <option
              v-for="c in candidates"
              :key="c.id"
              :value="c.id"
            >
              {{ c.name }}
            </option>
          </select>
          <Button
            size="sm"
            :disabled="!pick"
            data-action="inspector-add-dependency"
            @click="addDependency"
          >
            {{ t("pipeline.list.add") }}
          </Button>
        </div>
        <FieldProblems
          :id="fid('depends-on')"
          :problems="at('depends_on')"
        />
      </fieldset>
      <CheckField
        :id="fid('allow_failure')"
        :label="t('pipeline.fields.allowFailure.label')"
        :help="t('pipeline.fields.allowFailure.help')"
        :checked="raw.allow_failure === true"
        :problems="at('allow_failure')"
        @change="(v) => set(['allow_failure'], v || undefined)"
      />
    </section>

    <!-- What it runs -->
    <section
      v-if="container || has('commands')"
      class="flex flex-col gap-3"
      data-group="runs"
      aria-labelledby="group-runs"
    >
      <h3
        id="group-runs"
        class="text-sm font-semibold"
      >
        {{ t("pipeline.groups.runs") }}
      </h3>
      <TextField
        v-if="container"
        :id="fid('image')"
        :label="t('pipeline.fields.image.label')"
        :help="t('pipeline.fields.image.help')"
        :value="raw.image"
        :placeholder="t('pipeline.examples.image')"
        monospace
        :problems="at('image')"
        @change="(v) => set(['image'], v)"
      />
      <ListField
        :id="fid('commands')"
        :label="t('pipeline.fields.commands.label')"
        :help="type === 'compatibility_check' ? t('pipeline.fields.commands.helpLevel2') : t('pipeline.fields.commands.help')"
        :items="strings(raw.commands)"
        monospace
        :problems="at('commands')"
        @change="(v) => set(['commands'], v)"
      />
      <template v-if="container">
        <TextField
          :id="fid('workdir')"
          :label="t('pipeline.fields.workdir.label')"
          :help="t('pipeline.fields.workdir.help')"
          :value="raw.workdir"
          monospace
          :problems="at('workdir')"
          @change="(v) => set(['workdir'], v)"
        />
        <SelectField
          :id="fid('network')"
          :label="t('pipeline.fields.network.label')"
          :help="t('pipeline.fields.network.help')"
          :value="raw.network"
          :options="NETWORK"
          :empty="t('pipeline.options.network.default')"
          :problems="at('network')"
          @change="(v) => set(['network'], v)"
        />
        <MapField
          :id="fid('env')"
          :label="t('pipeline.fields.env.label')"
          :help="t('pipeline.fields.env.help')"
          :value="envValue"
          :problems="at('env')"
          @change="(v) => set(['env'], v)"
        />
        <ListField
          :id="fid('secrets')"
          :label="t('pipeline.fields.secrets.label')"
          :help="t('pipeline.fields.secrets.help')"
          :items="secretEnv"
          monospace
          :problems="at('secrets')"
          @change="(v) => setSecrets(v, secretFiles)"
        />
        <ListField
          :id="fid('secret-files')"
          :label="t('pipeline.fields.secretFiles.label')"
          :help="t('pipeline.fields.secretFiles.help')"
          :items="secretFiles"
          monospace
          @change="(v) => setSecrets(secretEnv, v)"
        />
        <ListField
          :id="fid('cache')"
          :label="t('pipeline.fields.cache.label')"
          :help="t('pipeline.fields.cache.help')"
          :items="strings(raw.cache)"
          monospace
          :problems="at('cache')"
          @change="(v) => set(['cache'], v)"
        />
      </template>
    </section>

    <!-- The type's own -->
    <section
      v-if="has('output') || has('level') || has('dockerfile') || has('environment') || has('approval')"
      class="flex flex-col gap-3"
      data-group="type"
      aria-labelledby="group-type"
    >
      <h3
        id="group-type"
        class="text-sm font-semibold"
      >
        {{ typeLabel(type) }}
      </h3>
      <TextField
        v-if="has('output')"
        :id="fid('output')"
        :label="t('pipeline.fields.output.label')"
        :help="t('pipeline.fields.output.help')"
        :value="raw.output"
        :placeholder="t('pipeline.examples.output')"
        monospace
        :problems="at('output')"
        @change="(v) => set(['output'], v)"
      />
      <template v-if="has('level')">
        <SelectField
          :id="fid('level')"
          :label="t('pipeline.fields.level.label')"
          :help="t('pipeline.fields.level.help')"
          :value="raw.level"
          :options="LEVELS"
          :problems="at('level')"
          @change="(v) => set(['level'], v === undefined ? undefined : Number(v))"
        />
        <TextField
          :id="fid('target-php')"
          :label="t('pipeline.fields.targetPhp.label')"
          :help="t('pipeline.fields.targetPhp.help')"
          :value="get('targets', 'php')"
          :placeholder="t('pipeline.examples.php')"
          :problems="at('targets', 'php')"
          @change="(v) => set(['targets', 'php'], v)"
        />
        <TextField
          :id="fid('target-node')"
          :label="t('pipeline.fields.targetNode.label')"
          :value="get('targets', 'node')"
          :placeholder="t('pipeline.examples.node')"
          :problems="at('targets', 'node')"
          @change="(v) => set(['targets', 'node'], v)"
        />
      </template>
      <template v-if="has('dockerfile')">
        <TextField
          :id="fid('dockerfile')"
          :label="t('pipeline.fields.dockerfile.label')"
          :help="t('pipeline.fields.dockerfile.help')"
          :value="raw.dockerfile"
          :placeholder="t('pipeline.examples.dockerfile')"
          monospace
          :problems="at('dockerfile')"
          @change="(v) => set(['dockerfile'], v)"
        />
        <TextField
          :id="fid('context')"
          :label="t('pipeline.fields.context.label')"
          :help="t('pipeline.fields.context.help')"
          :value="raw.context"
          :placeholder="t('pipeline.examples.context')"
          monospace
          :problems="at('context')"
          @change="(v) => set(['context'], v)"
        />
        <TextField
          :id="fid('target')"
          :label="t('pipeline.fields.target.label')"
          :help="t('pipeline.fields.target.help')"
          :value="raw.target"
          monospace
          :problems="at('target')"
          @change="(v) => set(['target'], v)"
        />
        <ListField
          :id="fid('build-secrets')"
          :label="t('pipeline.fields.buildSecrets.label')"
          :help="t('pipeline.fields.buildSecrets.help')"
          :items="strings(raw.build_secrets)"
          monospace
          :problems="at('build_secrets')"
          @change="(v) => set(['build_secrets'], v)"
        />
        <CheckField
          :id="fid('sbom')"
          :label="t('pipeline.fields.sbom.label')"
          :help="t('pipeline.fields.sbom.help')"
          :checked="raw.sbom !== false"
          :problems="at('sbom')"
          @change="(v) => set(['sbom'], v ? undefined : false)"
        />
      </template>
      <template v-if="has('environment')">
        <TextField
          :id="fid('environment')"
          :label="t('pipeline.fields.environment.label')"
          :help="t('pipeline.fields.environment.help')"
          :value="raw.environment"
          :placeholder="t('pipeline.examples.environment')"
          monospace
          :problems="at('environment')"
          @change="(v) => set(['environment'], v)"
        />
        <SelectField
          :id="fid('release-from')"
          :label="t('pipeline.fields.releaseFrom.label')"
          :help="t('pipeline.fields.releaseFrom.help')"
          :value="raw.release_from"
          :options="builds"
          :empty="t('pipeline.options.releaseFrom.only')"
          :problems="at('release_from')"
          @change="(v) => set(['release_from'], v)"
        />
      </template>
      <template v-if="has('approval')">
        <TextField
          :id="fid('instructions')"
          :label="t('pipeline.fields.instructions.label')"
          :help="t('pipeline.fields.instructions.help')"
          :value="get('approval', 'instructions')"
          multiline
          :problems="at('approval', 'instructions')"
          @change="(v) => set(['approval', 'instructions'], v)"
        />
        <SelectField
          :id="fid('self-approval')"
          :label="t('pipeline.fields.selfApproval.label')"
          :help="t('pipeline.fields.selfApproval.help')"
          :value="get('approval', 'self_approval')"
          :options="SELF"
          :empty="t('pipeline.options.selfApproval.solo')"
          :problems="at('approval', 'self_approval')"
          @change="(v) => set(['approval', 'self_approval'], v)"
        />
      </template>
    </section>

    <!-- Conditions -->
    <section
      class="flex flex-col gap-3"
      data-group="conditions"
      aria-labelledby="group-conditions"
    >
      <h3
        id="group-conditions"
        class="text-sm font-semibold"
      >
        {{ t("pipeline.groups.conditions") }}
      </h3>
      <SelectField
        :id="fid('status')"
        :label="t('pipeline.fields.status.label')"
        :value="get('when', 'status')"
        :options="STATUS"
        :empty="t('pipeline.options.status.on_success')"
        :problems="at('when', 'status')"
        @change="(v) => set(['when', 'status'], v)"
      />
      <ListField
        :id="fid('branches')"
        :label="t('pipeline.fields.branches.label')"
        :help="t('pipeline.fields.branches.help')"
        :items="strings(get('when', 'branches'))"
        :placeholder="t('pipeline.examples.branch')"
        monospace
        :problems="at('when', 'branches')"
        @change="(v) => set(['when', 'branches'], v)"
      />
      <fieldset
        class="flex flex-col gap-1"
        :data-field="fid('events')"
      >
        <legend class="text-sm font-medium">
          {{ t("pipeline.fields.events.label") }}
        </legend>
        <p class="text-xs text-fg-secondary">
          {{ t("pipeline.fields.events.help") }}
        </p>
        <label
          v-for="e in EVENTS"
          :key="e"
          class="flex items-center gap-2 text-sm"
        >
          <input
            type="checkbox"
            :checked="strings(get('when', 'events')).includes(e)"
            :data-event="e"
            @change="setEvent(e, ($event.target as HTMLInputElement).checked)"
          >
          {{ EVENT_LABELS[e] }}
        </label>
        <FieldProblems
          :id="fid('events')"
          :problems="at('when', 'events')"
        />
      </fieldset>
      <ListField
        :id="fid('paths-changed')"
        :label="t('pipeline.fields.pathsChanged.label')"
        :help="t('pipeline.fields.pathsChanged.help')"
        :items="strings(get('when', 'paths_changed'))"
        :placeholder="t('pipeline.examples.paths')"
        monospace
        :problems="at('when', 'paths_changed')"
        @change="(v) => set(['when', 'paths_changed'], v)"
      />
    </section>

    <!-- Retry and resources -->
    <section
      v-if="has('retry')"
      class="flex flex-col gap-3"
      data-group="retry"
      aria-labelledby="group-retry"
    >
      <h3
        id="group-retry"
        class="text-sm font-semibold"
      >
        {{ t("pipeline.groups.retry") }}
      </h3>
      <SelectField
        :id="fid('retry-max')"
        :label="t('pipeline.fields.retryMax.label')"
        :help="t('pipeline.fields.retryMax.help')"
        :value="get('retry', 'max')"
        :options="RETRY_MAX"
        :empty="t('pipeline.options.retryMax.none')"
        :problems="at('retry', 'max')"
        @change="(v) => set(['retry', 'max'], v === undefined ? undefined : Number(v))"
      />
      <SelectField
        :id="fid('retry-on')"
        :label="t('pipeline.fields.retryOn.label')"
        :value="get('retry', 'on')"
        :options="RETRY_ON"
        :empty="t('pipeline.options.retryOn.default')"
        :problems="at('retry', 'on')"
        @change="(v) => set(['retry', 'on'], v)"
      />
      <TextField
        :id="fid('memory')"
        :label="t('pipeline.fields.memory.label')"
        :help="t('pipeline.fields.memory.help')"
        :value="get('resources', 'memory_mb')?.toString()"
        :placeholder="t('pipeline.examples.memory')"
        :problems="at('resources', 'memory_mb')"
        @change="(v) => set(['resources', 'memory_mb'], num(v))"
      />
      <TextField
        :id="fid('cpus')"
        :label="t('pipeline.fields.cpus.label')"
        :value="get('resources', 'cpus')?.toString()"
        :placeholder="t('pipeline.examples.cpus')"
        :problems="at('resources', 'cpus')"
        @change="(v) => set(['resources', 'cpus'], num(v))"
      />
    </section>

    <!-- Artefacts and reports -->
    <section
      v-if="has('artifacts')"
      class="flex flex-col gap-3"
      data-group="artefacts"
      aria-labelledby="group-artefacts"
    >
      <h3
        id="group-artefacts"
        class="text-sm font-semibold"
      >
        {{ t("pipeline.groups.artefacts") }}
      </h3>
      <CheckField
        :id="fid('produces-workspace')"
        :label="t('pipeline.fields.producesWorkspace.label')"
        :help="t('pipeline.fields.producesWorkspace.help')"
        :checked="producesWorkspace"
        @change="(v) => setProduces(v, named)"
      />
      <MapField
        :id="fid('produces')"
        :label="t('pipeline.fields.produces.label')"
        :help="t('pipeline.fields.produces.help')"
        :value="named"
        :problems="at('artifacts', 'produces')"
        @change="(v) => setProduces(producesWorkspace, v)"
      />
      <ListField
        :id="fid('consumes')"
        :label="t('pipeline.fields.consumes.label')"
        :help="t('pipeline.fields.consumes.help')"
        :items="strings(get('artifacts', 'consumes'))"
        :placeholder="t('pipeline.examples.consumes')"
        monospace
        :problems="at('artifacts', 'consumes')"
        @change="(v) => set(['artifacts', 'consumes'], v)"
      />
      <ListField
        :id="fid('junit')"
        :label="t('pipeline.fields.junit.label')"
        :help="t('pipeline.fields.junit.help')"
        :items="strings(get('reports', 'junit'))"
        :placeholder="t('pipeline.examples.junit')"
        monospace
        :problems="at('reports', 'junit')"
        @change="(v) => set(['reports', 'junit'], v)"
      />
      <ListField
        :id="fid('coverage')"
        :label="t('pipeline.fields.coverage.label')"
        :help="t('pipeline.fields.coverage.help')"
        :items="strings(get('reports', 'coverage'))"
        :placeholder="t('pipeline.examples.coverage')"
        monospace
        :problems="at('reports', 'coverage')"
        @change="(v) => set(['reports', 'coverage'], v)"
      />
      <ListField
        :id="fid('audit')"
        :label="t('pipeline.fields.audit.label')"
        :help="t('pipeline.fields.audit.help')"
        :items="strings(get('reports', 'audit'))"
        monospace
        :problems="at('reports', 'audit')"
        @change="(v) => set(['reports', 'audit'], v)"
      />
    </section>

    <!-- Services -->
    <section
      v-if="has('services')"
      class="flex flex-col gap-3"
      data-group="services"
      aria-labelledby="group-services"
    >
      <h3
        id="group-services"
        class="text-sm font-semibold"
      >
        {{ t("pipeline.groups.services") }}
      </h3>
      <p class="text-xs text-fg-secondary">
        {{ t("pipeline.fields.services.help") }}
      </p>
      <fieldset
        v-for="(svc, i) in services"
        :key="i"
        class="flex flex-col gap-2 rounded border border-border p-2"
        :data-service="svc.name"
      >
        <legend class="px-1 text-sm font-medium">
          {{ svc.name || t("pipeline.fields.services.unnamed") }}
        </legend>
        <TextField
          :id="fid(`service-${i}-name`)"
          :label="t('pipeline.fields.serviceName.label')"
          :help="t('pipeline.fields.serviceName.help')"
          :value="svc.name"
          monospace
          :problems="at('services', String(i), 'name')"
          @change="(v) => setService(i, { name: v })"
        />
        <TextField
          :id="fid(`service-${i}-image`)"
          :label="t('pipeline.fields.serviceImage.label')"
          :value="svc.image"
          :placeholder="t('pipeline.examples.serviceImage')"
          monospace
          :problems="at('services', String(i), 'image')"
          @change="(v) => setService(i, { image: v })"
        />
        <MapField
          :id="fid(`service-${i}-env`)"
          :label="t('pipeline.fields.env.label')"
          :value="svc.env"
          :problems="at('services', String(i), 'env')"
          @change="(v) => setService(i, { env: v })"
        />
        <Button
          variant="ghost"
          size="sm"
          class="self-start"
          data-action="remove-service"
          @click="removeService(i)"
        >
          {{ t("pipeline.fields.services.remove", { name: svc.name ?? "" }) }}
        </Button>
      </fieldset>
      <Button
        variant="outline"
        size="sm"
        class="self-start"
        data-action="add-service"
        @click="addService"
      >
        {{ t("pipeline.fields.services.add") }}
      </Button>
    </section>
    <Button
      variant="outline"
      data-action="inspector-delete"
      @click="model.removeStage(stage.id)"
    >
      {{ t("pipeline.edit.delete") }}
    </Button>
  </aside>
</template>
