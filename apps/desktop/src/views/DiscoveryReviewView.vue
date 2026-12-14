<script setup lang="ts">
// The guided discovery review (UX S-05, W-2; Discovery Spec §15; E17-01, owner decisions
// 2026-12-10). A summary card, then one screen per group of questions, only for the fields the
// result asks about; each answer shows its evidence. Saving keeps the answers in the engine
// (discovery.answers.save), so re-runs keep them; writing the files is E17-03's.
import { EngineError } from "@veltrix/ipc-client";
import type { DiscoveryProfileGetResult, ProjectGetResult } from "@veltrix/ipc-types";
import { ArrowLeft } from "@lucide/vue";
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRoute, useRouter } from "vue-router";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import EvidenceLink from "@/components/veltrix/EvidenceLink.vue";
import { engine } from "@/ipc";
import DiscoveryFieldTable from "@/components/discovery/DiscoveryFieldTable.vue";
import { useMode } from "@/composables/useMode";
import {
  advancedAnswers,
  groups as groupQuestions,
  initialAnswer,
  summary,
  unanswered,
  words,
  type Group,
  type Question,
} from "@/lib/discovery";
import { toastError } from "@/lib/errors";
import { useEngineStore } from "@/stores/engine";

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const engineStore = useEngineStore();

const id = computed(() => String(route.params.projectId ?? ""));
const overview = ref<ProjectGetResult>();
const profile = ref<DiscoveryProfileGetResult>();
const error = ref<unknown>();
const step = ref(0);
const saving = ref(false);
/** Each field's answer, as the index of its choice ("0", "1", …) or "keep" / "none". */
const picked = ref<Record<string, string>>({});
let timer: ReturnType<typeof setTimeout> | undefined;
// Advanced mode shows every field in a table instead (E17-02).
const mode = useMode(id);
const advanced = computed(() => mode.mode.value === "advanced");
/** The advanced table's edits: field → value. */
const edits = ref<Record<string, unknown>>({});
const missing = computed(() => (profile.value ? unanswered(profile.value, edits.value) : []));

/** Discovery is still working: a run started, or one is going. */
const analysing = computed(() => {
  const s = overview.value?.discovery.state;
  return s === "running" || s === "rerunning";
});

async function load() {
  if (!id.value || engineStore.status.state !== "connected") return;
  clearTimeout(timer);
  try {
    overview.value = await engine.call("project.get", {}, { project_id: id.value });
    if (analysing.value) {
      // Check again shortly: the run finishes in seconds.
      timer = setTimeout(() => void load(), 1500);
      return;
    }
    profile.value = await engine.call("discovery.profile.get", {}, { project_id: id.value });
    error.value = undefined;
    step.value = 0;
    edits.value = {};
    picked.value = Object.fromEntries(
      groups.value.flatMap((g) => g.questions.map((q) => [q.field, start(q)])),
    );
  } catch (e) {
    if (e instanceof EngineError && e.code === "DISCOVERY_NOT_RUN") {
      profile.value = undefined;
      error.value = undefined;
    } else {
      error.value = e;
    }
  }
}
watch(
  () => [id.value, engineStore.connections] as const,
  () => void load(),
  { immediate: true },
);
onBeforeUnmount(() => clearTimeout(timer));

const groups = computed(() => (profile.value ? groupQuestions(profile.value) : []));
const current = computed(() => groups.value[step.value]);
const last = computed(() => step.value >= groups.value.length - 1);
const stack = computed(() => (profile.value ? summary(profile.value) : []));

/** The starting answer for a question: its proposal. */
function start(q: Question): string {
  if (q.kind === "keep") return q.proposed === null ? "none" : "keep";
  const i = q.choices.findIndex((c) => JSON.stringify(c.value) === JSON.stringify(initialAnswer(q)));
  return String(Math.max(i, 0));
}

/** Each field's question, in words (keys spelled out for the i18n checks). */
const QUESTIONS: Record<string, () => string> = {
  "project_root": () => t("discovery.field.project_root"),
  "app_language": () => t("discovery.field.app_language"),
  "app_type": () => t("discovery.field.app_type"),
  "framework": () => t("discovery.field.framework"),
  "package_managers_node": () => t("discovery.field.package_managers_node"),
  "runtime_php_selected": () => t("discovery.field.runtime_php_selected"),
  "runtime_node_selected": () => t("discovery.field.runtime_node_selected"),
  "runtime_php_constraint": () => t("discovery.field.runtime_php_constraint"),
  "runtime_node_constraint": () => t("discovery.field.runtime_node_constraint"),
  "build_dockerfile": () => t("discovery.field.build_dockerfile"),
  "services_primary_database": () => t("discovery.field.services_primary_database"),
  "services": () => t("discovery.field.services"),
  "services_redis": () => t("discovery.field.services_redis"),
  "queue_connection": () => t("discovery.field.queue_connection"),
  "processes_workers": () => t("discovery.field.processes_workers"),
  "processes_scheduler": () => t("discovery.field.processes_scheduler"),
  "processes_release_tasks": () => t("discovery.field.processes_release_tasks"),
  "migrations": () => t("discovery.field.migrations"),
  "processes_web": () => t("discovery.field.processes_web"),
  "build_script": () => t("discovery.field.build_script"),
  "build_static_output": () => t("discovery.field.build_static_output"),
  "env_variables": () => t("discovery.field.env_variables"),
  "env_secrets": () => t("discovery.field.env_secrets"),
  "env_from_source": () => t("discovery.field.env_from_source"),
  "php_extensions_implied": () => t("discovery.field.php_extensions_implied"),
  "php_extensions": () => t("discovery.field.php_extensions"),
};

/** Each group's title. */
const TITLES: Record<Group, () => string> = {
  which_app: () => t("discovery.group.which_app"),
  your_app: () => t("discovery.group.your_app"),
  database: () => t("discovery.group.database"),
  background: () => t("discovery.group.background"),
  migrations: () => t("discovery.group.migrations"),
  start: () => t("discovery.group.start"),
  settings: () => t("discovery.group.settings"),
  image: () => t("discovery.group.image"),
};

/** The field's question, in words; the field's name when there's no wording for it. */
function ask(field: string): string {
  return QUESTIONS[field.replaceAll(".", "_")]?.() ?? field;
}

/** Each field's answer, from what was picked. */
function answers(): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const g of groups.value) {
    for (const q of g.questions) {
      const p = picked.value[q.field];
      if (q.kind === "keep") out[q.field] = p === "none" ? null : q.proposed;
      else out[q.field] = q.choices[Number(p)]?.value ?? null;
    }
  }
  return out;
}

async function analyse() {
  try {
    await engine.call("discovery.run", {}, { project_id: id.value });
    await load();
  } catch (e) {
    toastError(e, t("discovery.analyseFailed"));
  }
}

async function next() {
  if (!last.value) {
    step.value += 1;
    return;
  }
  await save(answers());
}

/** Saves the advanced table: every edit, and every asked field with its current value. */
async function saveAdvanced() {
  if (!profile.value || missing.value.length) return;
  await save(advancedAnswers(profile.value, edits.value));
}

async function save(given: Record<string, unknown>) {
  if (!profile.value) return;
  saving.value = true;
  try {
    await engine.call(
      "discovery.answers.save",
      { run_id: profile.value.run_id, answers: given },
      { project_id: id.value },
    );
    toast.success(t("discovery.saved"));
    // Next: preview and write the files (E17-03).
    await router.push({ name: "files-review", params: { projectId: id.value } });
  } catch (e) {
    toastError(e, t("discovery.saveFailed"));
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <div class="flex max-w-3xl flex-col gap-6 p-10">
    <RouterLink
      :to="{ name: 'project', params: { projectId: id } }"
      class="inline-flex items-center gap-1 text-sm text-fg-secondary hover:text-fg"
    >
      <ArrowLeft
        class="size-4"
        aria-hidden="true"
      />
      {{ t("discovery.back") }}
    </RouterLink>

    <p
      v-if="engineStore.status.state !== 'connected' || (!overview && !error)"
      role="status"
      class="text-fg-secondary"
    >
      {{ t("settings.page.waiting") }}
    </p>
    <ErrorExplanation
      v-else-if="error"
      :error="error"
    />
    <section
      v-else-if="analysing"
      role="status"
      data-section="analysing"
      class="flex flex-col gap-2"
    >
      <h1 class="text-xl font-semibold">
        {{ t("discovery.analysing.title") }}
      </h1>
      <p class="text-fg-secondary">
        {{ t("discovery.analysing.description") }}
      </p>
    </section>
    <section
      v-else-if="!profile"
      data-section="not-run"
      class="flex flex-col gap-3"
    >
      <h1 class="text-xl font-semibold">
        {{ t("discovery.notRun.title") }}
      </h1>
      <p class="text-fg-secondary">
        {{ t("discovery.notRun.description") }}
      </p>
      <div>
        <Button @click="analyse">
          {{ t("discovery.notRun.action") }}
        </Button>
      </div>
    </section>
    <template v-else>
      <section
        class="flex flex-col gap-2 rounded-lg border border-border p-5"
        aria-labelledby="discovery-summary"
        data-section="summary"
      >
        <h1
          id="discovery-summary"
          class="text-lg font-semibold"
        >
          {{ t("discovery.summary.title") }}
        </h1>
        <p
          v-if="stack.length"
          class="font-mono text-sm"
        >
          {{ stack.join(" · ") }}
        </p>
        <p
          v-else
          class="text-fg-secondary"
        >
          {{ t("discovery.summary.none") }}
        </p>
      </section>

      <section
        v-if="advanced"
        class="flex flex-col gap-4"
        data-section="table"
      >
        <DiscoveryFieldTable
          :profile="profile"
          :edits="edits"
          :missing="missing"
          @edit="(field, value) => (edits = { ...edits, [field]: value })"
          @revert="(field) => { const { [field]: _, ...rest } = edits; edits = rest; }"
        />
        <p
          v-if="missing.length"
          role="alert"
          class="text-danger"
          data-section="missing"
        >
          {{ t("discovery.table.needAnswers", { fields: missing.join(", ") }) }}
        </p>
        <div class="flex justify-end">
          <Button
            :disabled="saving || missing.length > 0"
            @click="saveAdvanced"
          >
            {{ t("discovery.save") }}
          </Button>
        </div>
      </section>
      <p
        v-else-if="!groups.length"
        data-section="nothing"
        class="text-fg-secondary"
      >
        {{ t("discovery.nothingToAsk") }}
      </p>
      <section
        v-else-if="current"
        class="flex flex-col gap-5"
        :aria-labelledby="`group-${current.group}`"
        :data-group="current.group"
      >
        <header class="flex items-baseline justify-between gap-4">
          <h2
            :id="`group-${current.group}`"
            class="text-md font-semibold"
          >
            {{ TITLES[current.group]() }}
          </h2>
          <span class="text-sm text-fg-secondary">{{ t("discovery.step", { n: step + 1, total: groups.length }) }}</span>
        </header>

        <fieldset
          v-for="q in current.questions"
          :key="q.field"
          class="flex flex-col gap-2"
          :data-field="q.field"
        >
          <legend class="font-medium">
            {{ ask(q.field) }}
          </legend>
          <p
            v-for="r in q.reasons"
            :key="r"
            class="text-sm text-fg-secondary"
          >
            {{ r }}
          </p>
          <p
            v-if="q.kind === 'keep' && q.proposed !== null"
            class="rounded-sm bg-control px-2 py-1 font-mono text-sm"
            data-proposed
          >
            {{ words(q.proposed) }}
          </p>
          <RadioGroup
            v-model="picked[q.field]"
            :aria-label="ask(q.field)"
            class="flex flex-col gap-2"
          >
            <template v-if="q.kind === 'choose'">
              <div
                v-for="(c, i) in q.choices"
                :key="i"
                class="flex flex-wrap items-center gap-2"
              >
                <RadioGroupItem
                  :id="`${q.field}-${i}`"
                  :value="String(i)"
                />
                <label
                  :for="`${q.field}-${i}`"
                  class="font-mono text-sm"
                >{{ c.label }}</label>
                <EvidenceLink
                  v-for="(e, j) in c.evidence"
                  :key="j"
                  :path="e.file"
                  :line="e.line"
                />
              </div>
            </template>
            <template v-else>
              <div
                v-if="q.proposed !== null"
                class="flex items-center gap-2"
              >
                <RadioGroupItem
                  :id="`${q.field}-keep`"
                  value="keep"
                />
                <label :for="`${q.field}-keep`">{{ t("discovery.keep") }}</label>
              </div>
              <div class="flex items-center gap-2">
                <RadioGroupItem
                  :id="`${q.field}-none`"
                  value="none"
                />
                <label :for="`${q.field}-none`">{{ t("discovery.notNeeded") }}</label>
              </div>
            </template>
          </RadioGroup>
        </fieldset>
        <p class="text-sm text-fg-secondary">
          {{ t("discovery.advancedHint") }}
        </p>
      </section>

      <div
        v-if="!advanced && groups.length"
        class="flex justify-end gap-2"
      >
        <Button
          variant="outline"
          :disabled="step === 0"
          @click="step -= 1"
        >
          {{ t("discovery.previous") }}
        </Button>
        <Button
          :disabled="saving"
          @click="next"
        >
          {{ last ? t("discovery.save") : t("discovery.continue") }}
        </Button>
      </div>
    </template>
  </div>
</template>
