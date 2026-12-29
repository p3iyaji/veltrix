<script setup lang="ts">
// Pipeline settings (UX S-08; Config Spec §5.4; E21-05, owner decisions 2026-12-19): the
// pipeline's own fields, beside the stages: General (name, description, concurrency), Defaults
// (image, time limit, resources), Triggers (manual, Git polling, Git hooks, schedules) and
// Secrets (the declarations, with whether each has a value in the vault: names only, from
// secret.list). Each change is one undo step and the draft is checked as for stages. A Git hook
// trigger shows its hooks with Install / Remove (E23-02), a polling trigger its last and next
// check with Check now (E23-03), a schedule its next and last run and missed runs (E23-04);
// secret values are set with E27-02.
import SecretValue from "@/components/veltrix/SecretValue.vue";
import type { PipelineValidateResult, SecretListResult } from "@veltrix/ipc-types";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import GitHooks from "./GitHooks.vue";
import PollStatus from "./PollStatus.vue";
import ScheduleStatus from "./ScheduleStatus.vue";
import FieldProblems from "./fields/FieldProblems.vue";
import ListField from "./fields/ListField.vue";
import SelectField from "./fields/SelectField.vue";
import TextField from "./fields/TextField.vue";
import type { PipelineModel } from "./model";

type Finding = PipelineValidateResult["findings"][number];
type Trigger = Record<string, unknown> & { type?: string };
type Secret = { name?: string; description?: string };

const props = defineProps<{
  model: PipelineModel;
  findings: Finding[];
  /** The vault's pipeline secrets (names only), when known. */
  vault?: SecretListResult["secrets"];
  /** The project, for the Git hooks behind a Git hook trigger. */
  projectId?: string;
}>();
const emit = defineEmits<{ close: []; secretsChanged: [] }>();
const { t } = useI18n();

const p = computed<Record<string, unknown>>(() => props.model.pipeline.value ?? {});
const set = (path: string[], v: unknown) => props.model.setPipelineField(path, v);
function get(...path: string[]): unknown {
  let v: unknown = p.value;
  for (const k of path) v = v && typeof v === "object" ? (v as Record<string, unknown>)[k] : undefined;
  return v;
}
const strings = (v: unknown) => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);
/** The findings at `pointer`, or under it. */
const at = (pointer: string) => props.findings.filter((f) => f.pointer === pointer || f.pointer.startsWith(`${pointer}/`));
function num(v: string | undefined): number | string | undefined {
  if (v === undefined) return undefined;
  const n = Number(v);
  return Number.isFinite(n) ? n : v;
}

const CONCURRENCY = computed(() => [
  { value: "skip", label: t("pipeline.settings.concurrency.skip") },
  { value: "cancel_previous", label: t("pipeline.settings.concurrency.cancel_previous") },
]);

// ---- Triggers ----

const TRIGGER_TYPES = ["manual", "git_poll", "git_hook", "schedule"] as const;
/** The fields each trigger type has, besides `type`. */
const TRIGGER_FIELDS: Record<string, string[]> = {
  manual: [],
  git_poll: ["remote", "branches", "interval"],
  git_hook: ["events", "branches"],
  schedule: ["cron", "ref", "catch_up"],
};
const TRIGGER_LABELS: Record<string, string> = {
  get manual() { return t("pipeline.settings.triggers.types.manual"); },
  get git_poll() { return t("pipeline.settings.triggers.types.git_poll"); },
  get git_hook() { return t("pipeline.settings.triggers.types.git_hook"); },
  get schedule() { return t("pipeline.settings.triggers.types.schedule"); },
};
const triggerOptions = computed(() => TRIGGER_TYPES.map((v) => ({ value: v, label: TRIGGER_LABELS[v]! })));
const triggers = computed<Trigger[]>(() => (Array.isArray(p.value.triggers) ? (p.value.triggers as Trigger[]) : []));

function setTriggers(next: Trigger[]) {
  set(["triggers"], next);
}
function setTrigger(i: number, field: string, value: unknown) {
  setTriggers(
    triggers.value.map((tr, j) => {
      if (j !== i) return tr;
      const out: Trigger = { ...tr };
      const empty = value === undefined || (Array.isArray(value) && !value.length);
      if (empty) delete out[field];
      else out[field] = value;
      return out;
    }),
  );
}
/** A new type keeps only the fields it has too (branches, from polling to hooks). */
function retypeTrigger(i: number, type: string | undefined) {
  if (!type) return;
  setTriggers(
    triggers.value.map((tr, j) => {
      if (j !== i) return tr;
      const out: Trigger = { type };
      for (const f of TRIGGER_FIELDS[type] ?? []) if (tr[f] !== undefined) out[f] = tr[f];
      return out;
    }),
  );
}
/** The type the next added trigger gets. */
const newType = ref("git_poll");
function addTrigger() {
  const fresh: Record<string, Trigger> = {
    manual: { type: "manual" },
    git_poll: { type: "git_poll", branches: ["main"] },
    git_hook: { type: "git_hook", events: ["post-commit"] },
    schedule: { type: "schedule", cron: "0 3 * * *" },
  };
  setTriggers([...triggers.value, fresh[newType.value] ?? { type: newType.value }]);
}
const HOOK_EVENTS = ["post-commit", "post-merge", "pre-push"] as const;
function setHookEvent(i: number, event: string, on: boolean) {
  const now = strings(triggers.value[i]?.events).filter((e) => e !== event);
  setTrigger(i, "events", on ? HOOK_EVENTS.filter((e) => e === event || now.includes(e)) : now);
}
const CATCH_UP = computed(() => [{ value: "once", label: t("pipeline.settings.triggers.catchUp.once") }]);

// ---- Secrets ----
/** Secret names in the saved pipeline: only those can have a value set (E27-02). */
const savedNames = computed(() => {
  const base = props.model.baseValue() as { secrets?: { name?: string }[] } | null;
  return new Set((base?.secrets ?? []).map((x) => x.name).filter((n): n is string => !!n));
});

const secrets = computed<Secret[]>(() => (Array.isArray(p.value.secrets) ? (p.value.secrets as Secret[]) : []));
function setSecret(i: number, field: "name" | "description", value: string | undefined) {
  set(
    ["secrets"],
    secrets.value.map((s, j) => {
      if (j !== i) return s;
      const out: Secret = { ...s };
      if (value === undefined) delete out[field];
      else out[field] = value;
      return out;
    }),
  );
}
function addSecret() {
  const taken = new Set(secrets.value.map((s) => s.name));
  let n = 1;
  while (taken.has(`NEW_SECRET_${n}`)) n++;
  set(["secrets"], [...secrets.value, { name: `NEW_SECRET_${n}` }]);
}
function removeSecret(i: number) {
  set(["secrets"], secrets.value.filter((_, j) => j !== i));
}
/** Whether the vault holds a value for `name`, and its version. */
function stored(name: string | undefined) {
  return name ? props.vault?.find((s) => s.name === name) : undefined;
}
</script>

<template>
  <aside
    class="flex w-96 flex-col gap-4 overflow-y-auto rounded-lg border border-border p-4"
    aria-labelledby="pipeline-settings"
    data-section="settings"
  >
    <div class="flex items-start justify-between gap-2">
      <h2
        id="pipeline-settings"
        class="text-md font-medium"
      >
        {{ t("pipeline.settings.title") }}
      </h2>
      <Button
        variant="ghost"
        size="sm"
        data-action="close-settings"
        @click="emit('close')"
      >
        {{ t("pipeline.inspector.close") }}
      </Button>
    </div>

    <section
      class="flex flex-col gap-3"
      data-group="general"
      aria-labelledby="settings-general"
    >
      <h3
        id="settings-general"
        class="text-sm font-semibold"
      >
        {{ t("pipeline.settings.general") }}
      </h3>
      <TextField
        id="pipeline-field-name"
        :label="t('pipeline.fields.name.label')"
        :help="t('pipeline.settings.nameHelp')"
        :value="p.name"
        :problems="at('/name')"
        @change="(v) => set(['name'], v)"
      />
      <TextField
        id="pipeline-field-description"
        :label="t('pipeline.fields.description.label')"
        :value="p.description"
        multiline
        :problems="at('/description')"
        @change="(v) => set(['description'], v)"
      />
      <SelectField
        id="pipeline-field-concurrency"
        :label="t('pipeline.settings.concurrency.label')"
        :help="t('pipeline.settings.concurrency.help')"
        :value="p.concurrency"
        :options="CONCURRENCY"
        :empty="t('pipeline.settings.concurrency.queue')"
        :problems="at('/concurrency')"
        @change="(v) => set(['concurrency'], v)"
      />
    </section>

    <section
      class="flex flex-col gap-3"
      data-group="defaults"
      aria-labelledby="settings-defaults"
    >
      <h3
        id="settings-defaults"
        class="text-sm font-semibold"
      >
        {{ t("pipeline.settings.defaults") }}
      </h3>
      <p class="text-xs text-fg-secondary">
        {{ t("pipeline.settings.defaultsHelp") }}
      </p>
      <TextField
        id="pipeline-field-default-image"
        :label="t('pipeline.fields.image.label')"
        :value="get('defaults', 'image')"
        :placeholder="t('pipeline.examples.image')"
        monospace
        :problems="at('/defaults/image')"
        @change="(v) => set(['defaults', 'image'], v)"
      />
      <TextField
        id="pipeline-field-default-timeout"
        :label="t('pipeline.fields.timeout.label')"
        :value="get('defaults', 'timeout')"
        :placeholder="t('pipeline.examples.timeout')"
        :problems="at('/defaults/timeout')"
        @change="(v) => set(['defaults', 'timeout'], v)"
      />
      <TextField
        id="pipeline-field-default-memory"
        :label="t('pipeline.fields.memory.label')"
        :value="get('defaults', 'resources', 'memory_mb')?.toString()"
        :placeholder="t('pipeline.examples.memory')"
        :problems="at('/defaults/resources/memory_mb')"
        @change="(v) => set(['defaults', 'resources', 'memory_mb'], num(v))"
      />
      <TextField
        id="pipeline-field-default-cpus"
        :label="t('pipeline.fields.cpus.label')"
        :value="get('defaults', 'resources', 'cpus')?.toString()"
        :placeholder="t('pipeline.examples.cpus')"
        :problems="at('/defaults/resources/cpus')"
        @change="(v) => set(['defaults', 'resources', 'cpus'], num(v))"
      />
    </section>

    <section
      class="flex flex-col gap-3"
      data-group="triggers"
      aria-labelledby="settings-triggers"
    >
      <h3
        id="settings-triggers"
        class="text-sm font-semibold"
      >
        {{ t("pipeline.settings.triggers.title") }}
      </h3>
      <p class="text-xs text-fg-secondary">
        {{ t("pipeline.settings.triggers.help") }}
      </p>
      <FieldProblems
        id="pipeline-field-triggers"
        :problems="findings.filter((f) => f.pointer === '/triggers')"
      />
      <fieldset
        v-for="(tr, i) in triggers"
        :key="i"
        class="flex flex-col gap-2 rounded border border-border p-2"
        :data-trigger="i"
      >
        <legend class="px-1 text-sm font-medium">
          {{ TRIGGER_LABELS[tr.type ?? ""] ?? tr.type }}
        </legend>
        <SelectField
          :id="`trigger-${i}-type`"
          :label="t('pipeline.fields.type.label')"
          :value="tr.type"
          :options="triggerOptions"
          :problems="at(`/triggers/${i}/type`)"
          @change="(v) => retypeTrigger(i, v)"
        />
        <template v-if="tr.type === 'git_poll'">
          <ListField
            :id="`trigger-${i}-branches`"
            :label="t('pipeline.fields.branches.label')"
            :help="t('pipeline.settings.triggers.branchesHelp')"
            :items="strings(tr.branches)"
            :placeholder="t('pipeline.examples.branch')"
            monospace
            :problems="at(`/triggers/${i}/branches`)"
            @change="(v) => setTrigger(i, 'branches', v)"
          />
          <TextField
            :id="`trigger-${i}-interval`"
            :label="t('pipeline.settings.triggers.interval')"
            :help="t('pipeline.settings.triggers.intervalHelp')"
            :value="tr.interval"
            :placeholder="t('pipeline.examples.interval')"
            :problems="at(`/triggers/${i}/interval`)"
            @change="(v) => setTrigger(i, 'interval', v)"
          />
          <TextField
            :id="`trigger-${i}-remote`"
            :label="t('pipeline.settings.triggers.remote')"
            :value="tr.remote"
            :placeholder="t('pipeline.examples.remote')"
            monospace
            :problems="at(`/triggers/${i}/remote`)"
            @change="(v) => setTrigger(i, 'remote', v)"
          />
          <PollStatus
            v-if="projectId && strings(tr.branches).length"
            :project-id="projectId"
            :remote="typeof tr.remote === 'string' ? tr.remote : undefined"
            :branches="strings(tr.branches)"
          />
        </template>
        <template v-if="tr.type === 'git_hook'">
          <fieldset
            class="flex flex-col gap-1"
            :data-field="`trigger-${i}-events`"
          >
            <legend class="text-sm font-medium">
              {{ t("pipeline.settings.triggers.hookEvents") }}
            </legend>
            <label
              v-for="e in HOOK_EVENTS"
              :key="e"
              class="flex items-center gap-2 font-mono text-sm"
            >
              <input
                type="checkbox"
                :checked="strings(tr.events).includes(e)"
                :data-hook-event="e"
                @change="setHookEvent(i, e, ($event.target as HTMLInputElement).checked)"
              >
              {{ e }}
            </label>
            <FieldProblems
              :id="`trigger-${i}-events`"
              :problems="at(`/triggers/${i}/events`)"
            />
          </fieldset>
          <ListField
            :id="`trigger-${i}-branches`"
            :label="t('pipeline.fields.branches.label')"
            :help="t('pipeline.fields.branches.help')"
            :items="strings(tr.branches)"
            :placeholder="t('pipeline.examples.branch')"
            monospace
            :problems="at(`/triggers/${i}/branches`)"
            @change="(v) => setTrigger(i, 'branches', v)"
          />
          <GitHooks
            v-if="projectId && strings(tr.events).length"
            :project-id="projectId"
            :events="strings(tr.events)"
          />
        </template>
        <template v-if="tr.type === 'schedule'">
          <TextField
            :id="`trigger-${i}-cron`"
            :label="t('pipeline.settings.triggers.cron')"
            :help="t('pipeline.settings.triggers.cronHelp')"
            :value="tr.cron"
            :placeholder="t('pipeline.examples.cron')"
            monospace
            :problems="at(`/triggers/${i}/cron`)"
            @change="(v) => setTrigger(i, 'cron', v)"
          />
          <TextField
            :id="`trigger-${i}-ref`"
            :label="t('pipeline.settings.triggers.ref')"
            :help="t('pipeline.settings.triggers.refHelp')"
            :value="tr.ref"
            :placeholder="t('pipeline.examples.ref')"
            monospace
            :problems="at(`/triggers/${i}/ref`)"
            @change="(v) => setTrigger(i, 'ref', v)"
          />
          <SelectField
            :id="`trigger-${i}-catch-up`"
            :label="t('pipeline.settings.triggers.catchUp.label')"
            :help="t('pipeline.settings.triggers.catchUp.help')"
            :value="tr.catch_up"
            :options="CATCH_UP"
            :empty="t('pipeline.settings.triggers.catchUp.none')"
            :problems="at(`/triggers/${i}/catch_up`)"
            @change="(v) => setTrigger(i, 'catch_up', v)"
          />
          <ScheduleStatus
            v-if="projectId && typeof tr.cron === 'string'"
            :project-id="projectId"
            :cron="tr.cron"
            :reference="typeof tr.ref === 'string' ? tr.ref : undefined"
          />
        </template>
        <Button
          variant="ghost"
          size="sm"
          class="self-start"
          data-action="remove-trigger"
          @click="setTriggers(triggers.filter((_, j) => j !== i))"
        >
          {{ t("pipeline.settings.triggers.remove") }}
        </Button>
      </fieldset>
      <div class="flex items-end gap-2">
        <SelectField
          id="pipeline-new-trigger"
          class="flex-1"
          :label="t('pipeline.settings.triggers.newType')"
          :value="newType"
          :options="triggerOptions"
          @change="(v) => (newType = v ?? 'git_poll')"
        />
        <Button
          variant="outline"
          size="sm"
          data-action="add-trigger"
          @click="addTrigger"
        >
          {{ t("pipeline.settings.triggers.add") }}
        </Button>
      </div>
    </section>

    <section
      class="flex flex-col gap-3"
      data-group="secrets"
      aria-labelledby="settings-secrets"
    >
      <h3
        id="settings-secrets"
        class="text-sm font-semibold"
      >
        {{ t("pipeline.settings.secrets.title") }}
      </h3>
      <p class="text-xs text-fg-secondary">
        {{ t("pipeline.settings.secrets.help") }}
      </p>
      <fieldset
        v-for="(sec, i) in secrets"
        :key="i"
        class="flex flex-col gap-2 rounded border border-border p-2"
        :data-secret="sec.name"
      >
        <legend class="px-1 font-mono text-sm font-medium">
          {{ sec.name }}
        </legend>
        <TextField
          :id="`secret-${i}-name`"
          :label="t('pipeline.settings.secrets.name')"
          :help="t('pipeline.settings.secrets.nameHelp')"
          :value="sec.name"
          monospace
          :problems="at(`/secrets/${i}/name`)"
          @change="(v) => setSecret(i, 'name', v)"
        />
        <TextField
          :id="`secret-${i}-description`"
          :label="t('pipeline.fields.description.label')"
          :value="sec.description"
          :problems="at(`/secrets/${i}/description`)"
          @change="(v) => setSecret(i, 'description', v)"
        />
        <p
          v-if="vault === undefined || !projectId || !sec.name"
          class="text-sm"
          data-secret-value
        >
          {{ t("pipeline.settings.secrets.unknown") }}
        </p>
        <SecretValue
          v-else
          :project-id="projectId"
          :environment="null"
          :name="sec.name"
          :stored="stored(sec.name) ?? null"
          :unsaved="!savedNames.has(sec.name)"
          @changed="emit('secretsChanged')"
        />
        <Button
          variant="ghost"
          size="sm"
          class="self-start"
          data-action="remove-secret"
          @click="removeSecret(i)"
        >
          {{ t("pipeline.settings.secrets.remove", { name: sec.name ?? "" }) }}
        </Button>
      </fieldset>
      <Button
        id="pipeline-add-secret"
        variant="outline"
        size="sm"
        class="self-start"
        data-action="add-secret"
        @click="addSecret"
      >
        {{ t("pipeline.settings.secrets.add") }}
      </Button>
    </section>
  </aside>
</template>
