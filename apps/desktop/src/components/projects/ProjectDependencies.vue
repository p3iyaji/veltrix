<script setup lang="ts">
// Dependencies (UX S-16; E19-05, owner decisions 2026-12-17): the project's runtimes and
// services with their status and where their constraints come from, the compatibility reports
// (Level 1 on the folder as it is, the latest Level 2), update proposals by policy, Change
// version (dependencies.set, then the commit offer) and Test with… (Level 2 on the last
// commit with the chosen versions as targets, no file changed).
import { EngineError } from "@veltrix/ipc-client";
import type { CompatReport, DependenciesGetResult, Event, Job } from "@veltrix/ipc-types";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import type { CheckStatus } from "@/components/veltrix/status";
import { useTopic } from "@/composables/useTopic";
import { engine } from "@/ipc";
import { toastError } from "@/lib/errors";

const props = defineProps<{ projectId: string }>();
const { t } = useI18n();

type Runtime = DependenciesGetResult["runtimes"][number];
type Service = DependenciesGetResult["services"][number];
type Proposal = DependenciesGetResult["proposals"][number];
type Choice = Runtime["choices"][number];

const deps = ref<DependenciesGetResult>();
const level1 = ref<CompatReport>();
const level2 = ref<CompatReport & { cached?: boolean }>();
const error = ref<unknown>();
const checking = ref(false);

/** The project's versions and Level 1 on its folder; the latest Level 2 if there is one. */
async function load(check = false) {
  const meta = { project_id: props.projectId };
  try {
    deps.value = await engine.call("dependencies.get", { check }, meta);
    level1.value = (await engine.call("compat.check", {}, meta)).report;
    error.value = undefined;
  } catch (e) {
    error.value = e;
    return;
  }
  try {
    level2.value = (await engine.call("compat.report.get", { level: 2 }, meta)).report;
  } catch (e) {
    if (!(e instanceof EngineError && e.code === "COMPAT_REPORT_NOT_FOUND")) toastError(e, t("dependencies.level2.loadFailed"));
  }
}
watch(() => props.projectId, () => void load(), { immediate: true });

async function checkForUpdates() {
  checking.value = true;
  await load(true);
  checking.value = false;
}

// ---- Status ----

const SOON_DAYS = 183;

/** A catalogue status as the screen shows it: supported, ending soon, end of life. */
function look(status: string | null | undefined, eol: string | null | undefined): { status: CheckStatus; label: string } {
  if (!status) return { status: "unknown", label: t("dependencies.status.notInCatalogue") };
  if (status === "eol") return { status: "failed", label: t("dependencies.status.eol") };
  if (eol && (Date.parse(eol) - Date.now()) / 86_400_000 <= SOON_DAYS) {
    return { status: "warning", label: t("dependencies.status.endingSoon", { date: eol }) };
  }
  if (status === "preview") return { status: "warning", label: t("dependencies.status.preview") };
  if (status === "innovation") return { status: "warning", label: t("dependencies.status.innovation") };
  return { status: "passed", label: t("dependencies.status.supported") };
}

const RUNTIME_NAMES: Record<string, string> = { php: "PHP", node: "Node.js" };
const ENGINE_NAMES: Record<string, string> = { mysql: "MySQL", mariadb: "MariaDB", postgresql: "PostgreSQL", redis: "Redis", sqlite: "SQLite" };

// ---- Change version and Test with… ----

/** The row being edited: `runtime:php` or `service:<name>`. */
const editing = ref<string>();
const picked = ref<string>("");
const saving = ref(false);

function edit(key: string, current: string) {
  editing.value = editing.value === key ? undefined : key;
  picked.value = current;
}

function choiceNote(c: Choice): string {
  const notes: string[] = [];
  if (c.recommended) notes.push(t("dependencies.choice.recommended"));
  if (!c.allowed) notes.push(t("dependencies.choice.notAllowed"));
  if (c.upgrade_in_place === false) notes.push(t("dependencies.choice.notInPlace"));
  notes.push(look(c.status, c.eol).label);
  return notes.join(" · ");
}

/** What dependencies.set and compat.test take for a row and a version. */
function change(key: string, version: string): { runtimes?: Record<string, string>; services?: Record<string, string> } {
  const [kind, name] = key.split(":") as [string, string];
  return kind === "runtime" ? { runtimes: { [name]: version } } : { services: { [name]: version } };
}

/** Offers the commit once dependencies.json changed. */
const commitOffer = ref(false);
const commitMessage = ref("");
const committing = ref(false);

async function save(key: string, version: string) {
  saving.value = true;
  try {
    const r = await engine.call("dependencies.set", change(key, version), { project_id: props.projectId });
    editing.value = undefined;
    if (r.changed) {
      toast.success(r.catalogue_moved ? t("dependencies.saved.withCatalogue", { version: r.catalogue_version }) : t("dependencies.saved.plain"));
      commitOffer.value = true;
      commitMessage.value = t("dependencies.commit.message");
    }
    await load();
  } catch (e) {
    toastError(e, t("dependencies.saveFailed"));
  } finally {
    saving.value = false;
  }
}

async function accept(p: Proposal) {
  if (p.kind === "catalogue") {
    saving.value = true;
    try {
      const r = await engine.call("dependencies.set", { catalogue_version: p.to }, { project_id: props.projectId });
      if (r.changed) {
        toast.success(t("dependencies.saved.catalogue", { version: p.to }));
        commitOffer.value = true;
        commitMessage.value = t("dependencies.commit.catalogueMessage", { version: p.to });
      }
      await load();
    } catch (e) {
      toastError(e, t("dependencies.saveFailed"));
    } finally {
      saving.value = false;
    }
    return;
  }
  await save(`${p.kind}:${p.key}`, p.to);
}

async function commit() {
  committing.value = true;
  try {
    const r = await engine.call(
      "git.commit",
      { message: commitMessage.value, paths: [".veltrix/dependencies.json"] },
      { project_id: props.projectId },
    );
    toast.success(r.sha ? t("dependencies.commit.done", { sha: r.sha.slice(0, 7) }) : t("dependencies.commit.nothing"));
    commitOffer.value = false;
    await load();
  } catch (e) {
    toastError(e, t("dependencies.commit.failed"));
  } finally {
    committing.value = false;
  }
}

// ---- Level 2 ----

const job = ref<Pick<Job, "job_id" | "state">>();
const testing = computed(() => job.value !== undefined);

async function test(targets: Record<string, string>) {
  try {
    const r = await engine.call("compat.test", { targets }, { project_id: props.projectId });
    job.value = { job_id: r.job_id, state: r.state };
    editing.value = undefined;
    toast.success(t("dependencies.level2.started"));
  } catch (e) {
    toastError(e, t("dependencies.level2.failed"));
  }
}

function testKey(key: string, version: string) {
  const name = key.split(":")[1] ?? key;
  void test({ [name]: version });
}

async function testProposal(p: Proposal) {
  await test({ [p.key]: p.to });
}

async function jobChanged() {
  if (!job.value) return;
  const { job: j } = await engine.call("job.get", { job_id: job.value.job_id });
  if (j.finished_at) {
    job.value = undefined;
    if (j.state === "succeeded" && j.result) {
      level2.value = j.result as unknown as CompatReport & { cached?: boolean };
    } else {
      toastError(j.error ? new EngineError(j.error as never) : new Error(j.state), t("dependencies.level2.failed"));
    }
  } else {
    job.value = { job_id: j.job_id, state: j.state };
  }
}

useTopic(
  () => (job.value ? `job/${job.value.job_id}` : undefined),
  (e: Event) => {
    if (e.type === "state") void jobChanged();
  },
);

// ---- Reports ----

/** A report's checks that need attention, then the rest. */
function problems(r: CompatReport) {
  return r.checks.filter((c) => c.status !== "passed");
}
const showAll1 = ref(false);
const showAll2 = ref(false);

function summary(r: CompatReport): string {
  const s = r.summary;
  return t("dependencies.report.summary", { passed: s.passed, failed: s.failed, warning: s.warning, notRun: s.not_run });
}

function targetsText(r: CompatReport): string {
  return Object.entries(r.targets)
    .map(([k, v]) => `${RUNTIME_NAMES[k] ?? k} ${v}`)
    .join(", ");
}

function rowStatus(row: Runtime | Service) {
  return look(row.status, row.eol);
}

function serviceKey(s: Service) {
  return `service:${s.name}`;
}
</script>

<template>
  <div class="flex flex-col gap-6">
    <ErrorExplanation
      v-if="error"
      :error="error"
    />
    <p
      v-else-if="!deps"
      class="text-fg-secondary"
    >
      {{ t("dependencies.loading") }}
    </p>
    <template v-else>
      <div class="flex flex-wrap items-center justify-between gap-3">
        <p
          class="text-sm text-fg-secondary"
          data-section="catalogue"
        >
          {{ t("dependencies.catalogue", { named: deps.catalogue.named ?? "–", newest: deps.catalogue.newest }) }}
        </p>
        <Button
          variant="outline"
          :disabled="checking"
          data-action="check-updates"
          @click="checkForUpdates"
        >
          {{ t("dependencies.checkUpdates") }}
        </Button>
      </div>

      <!-- The commit offer, after dependencies.json changed. -->
      <section
        v-if="commitOffer"
        class="flex flex-col gap-2 rounded-lg border border-border p-4"
        aria-labelledby="deps-commit"
        data-section="commit"
      >
        <h2
          id="deps-commit"
          class="text-md font-medium"
        >
          {{ t("dependencies.commit.title") }}
        </h2>
        <label
          for="deps-commit-message"
          class="text-sm"
        >{{ t("dependencies.commit.label") }}</label>
        <input
          id="deps-commit-message"
          v-model="commitMessage"
          class="rounded-md border border-border bg-surface px-3 py-1.5 text-sm"
          data-user-text
        >
        <div class="flex gap-2">
          <Button
            :disabled="committing || !commitMessage.trim()"
            data-action="commit"
            @click="commit"
          >
            {{ t("dependencies.commit.action") }}
          </Button>
          <Button
            variant="ghost"
            data-action="commit-later"
            @click="commitOffer = false"
          >
            {{ t("dependencies.commit.later") }}
          </Button>
        </div>
      </section>

      <!-- Update proposals (Catalogue Spec §11.2). -->
      <section
        v-if="deps.proposals.length"
        class="flex flex-col gap-2"
        aria-labelledby="deps-proposals"
        data-section="proposals"
      >
        <h2
          id="deps-proposals"
          class="text-md font-medium"
        >
          {{ t("dependencies.proposals.title") }}
        </h2>
        <ul class="flex flex-col gap-2">
          <li
            v-for="p in deps.proposals"
            :key="`${p.kind}:${p.key}`"
            class="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border p-4"
            :data-proposal="`${p.kind}:${p.key}`"
          >
            <div class="flex flex-col gap-1">
              <span class="font-medium">{{ t("dependencies.proposals.change", { what: p.kind === "catalogue" ? t("dependencies.proposals.catalogue") : (RUNTIME_NAMES[p.key] ?? p.key), from: p.from ?? "–", to: p.to }) }}</span>
              <span
                class="text-sm text-fg-secondary"
                data-user-text
              >{{ p.reason }}</span>
              <span
                v-if="p.level2_recommended"
                class="text-sm text-fg-secondary"
              >{{ t("dependencies.proposals.testFirst") }}</span>
            </div>
            <div class="flex gap-2">
              <Button
                v-if="p.level2_recommended"
                variant="outline"
                :disabled="testing"
                data-action="proposal-test"
                @click="testProposal(p)"
              >
                {{ t("dependencies.testWith") }}
              </Button>
              <Button
                :disabled="saving"
                data-action="proposal-accept"
                @click="accept(p)"
              >
                {{ t("dependencies.proposals.accept") }}
              </Button>
            </div>
          </li>
        </ul>
      </section>

      <!-- Runtimes and services. -->
      <section
        class="flex flex-col gap-2"
        aria-labelledby="deps-versions"
        data-section="versions"
      >
        <h2
          id="deps-versions"
          class="text-md font-medium"
        >
          {{ t("dependencies.versions.title") }}
        </h2>
        <ul class="flex flex-col gap-2">
          <li
            v-for="row in [
              ...deps.runtimes.map((r) => ({ key: `runtime:${r.id}`, name: RUNTIME_NAMES[r.id] ?? r.id, version: r.selected, row: r as Runtime | Service, source: r.constraint ? t('dependencies.versions.constraint', { constraint: r.constraint, source: r.constraint_source ?? '–' }) : t('dependencies.versions.noConstraint'), choices: r.choices })),
              ...deps.services.map((s) => ({ key: serviceKey(s), name: `${s.name} (${ENGINE_NAMES[s.engine] ?? s.engine})`, version: s.version, row: s as Runtime | Service, source: s.managed ? t('dependencies.versions.managed') : t('dependencies.versions.external'), choices: s.choices })),
            ]"
            :key="row.key"
            class="flex flex-col gap-3 rounded-lg border border-border p-4"
            :data-row="row.key"
          >
            <div class="flex flex-wrap items-center justify-between gap-3">
              <div class="flex flex-col gap-1">
                <span class="font-medium">{{ row.name }} <span class="font-mono">{{ row.version }}</span></span>
                <span
                  class="text-sm text-fg-secondary"
                  data-user-text
                >{{ row.source }}</span>
              </div>
              <div class="flex items-center gap-2">
                <StatusBadge
                  v-if="row.choices"
                  :status="rowStatus(row.row).status"
                  :label="rowStatus(row.row).label"
                />
                <Button
                  v-if="row.choices?.length"
                  variant="outline"
                  :aria-expanded="editing === row.key"
                  data-action="edit"
                  @click="edit(row.key, row.version)"
                >
                  {{ t("dependencies.versions.change") }}
                </Button>
              </div>
            </div>
            <fieldset
              v-if="editing === row.key && row.choices"
              class="flex flex-col gap-3 border-t border-border pt-3"
              data-section="picker"
            >
              <legend class="sr-only">
                {{ t("dependencies.versions.pick", { name: row.name }) }}
              </legend>
              <RadioGroup
                v-model="picked"
                class="flex flex-col gap-2"
              >
                <label
                  v-for="c in row.choices"
                  :key="c.version"
                  :for="`deps-${row.key}-${c.version}`"
                  class="flex items-center gap-2 text-sm"
                  :class="c.allowed ? 'cursor-pointer' : 'text-fg-secondary'"
                >
                  <RadioGroupItem
                    :id="`deps-${row.key}-${c.version}`"
                    :value="c.version"
                    :disabled="!c.allowed"
                  />
                  <span class="font-mono">{{ c.version }}</span>
                  <span class="text-fg-secondary">{{ choiceNote(c) }}</span>
                </label>
              </RadioGroup>
              <div class="flex flex-wrap gap-2">
                <Button
                  :disabled="saving || picked === row.version"
                  data-action="use-version"
                  @click="save(row.key, picked)"
                >
                  {{ t("dependencies.versions.use", { version: picked }) }}
                </Button>
                <Button
                  variant="outline"
                  :disabled="testing || picked === row.version"
                  data-action="test-version"
                  @click="testKey(row.key, picked)"
                >
                  {{ t("dependencies.versions.test", { version: picked }) }}
                </Button>
                <Button
                  variant="ghost"
                  @click="editing = undefined"
                >
                  {{ t("dependencies.versions.cancel") }}
                </Button>
              </div>
            </fieldset>
          </li>
        </ul>
      </section>

      <!-- Level 1, on the folder as it is. -->
      <section
        v-if="level1"
        class="flex flex-col gap-2"
        aria-labelledby="deps-level1"
        data-section="level1"
      >
        <h2
          id="deps-level1"
          class="text-md font-medium"
        >
          {{ t("dependencies.level1.title") }}
        </h2>
        <p class="text-sm text-fg-secondary">
          {{ summary(level1) }}
          <span v-if="level1.commit === null">· {{ t("dependencies.level1.uncommitted") }}</span>
        </p>
        <ul class="flex flex-col gap-2">
          <li
            v-for="c in (showAll1 ? level1.checks : problems(level1))"
            :key="`${c.id}-${c.message}`"
            class="flex items-start gap-2"
            :data-check="c.id"
          >
            <StatusBadge :status="c.status" />
            <span>
              <span class="font-mono text-sm">{{ c.id }}</span>
              <span data-user-text> {{ c.message }}</span>
            </span>
          </li>
        </ul>
        <p
          v-if="!problems(level1).length && !showAll1"
          data-level1="clear"
        >
          {{ t("dependencies.level1.clear") }}
        </p>
        <div>
          <Button
            variant="ghost"
            data-action="all-checks-1"
            @click="showAll1 = !showAll1"
          >
            {{ showAll1 ? t("dependencies.report.problemsOnly") : t("dependencies.report.all") }}
          </Button>
        </div>
      </section>

      <!-- Level 2: the latest test in containers. -->
      <section
        class="flex flex-col gap-2"
        aria-labelledby="deps-level2"
        data-section="level2"
      >
        <h2
          id="deps-level2"
          class="text-md font-medium"
        >
          {{ t("dependencies.level2.title") }}
        </h2>
        <p
          v-if="testing"
          role="status"
          data-level2="running"
        >
          {{ t("dependencies.level2.running") }}
        </p>
        <template v-if="level2">
          <p class="text-sm text-fg-secondary">
            {{ t("dependencies.level2.of", { targets: targetsText(level2), commit: (level2.commit ?? "").slice(0, 7) }) }}
            · {{ summary(level2) }}
            <span v-if="level2.cached">· {{ t("dependencies.level2.cached") }}</span>
          </p>
          <ul class="flex flex-col gap-2">
            <li
              v-for="c in (showAll2 ? level2.checks : problems(level2))"
              :key="`${c.id}-${c.message}`"
              class="flex items-start gap-2"
              :data-check="c.id"
            >
              <StatusBadge :status="c.status" />
              <span>
                <span class="font-mono text-sm">{{ c.id }}</span>
                <span data-user-text> {{ c.message }}</span>
              </span>
            </li>
          </ul>
          <div>
            <Button
              variant="ghost"
              data-action="all-checks-2"
              @click="showAll2 = !showAll2"
            >
              {{ showAll2 ? t("dependencies.report.problemsOnly") : t("dependencies.report.all") }}
            </Button>
          </div>
          <ul
            v-if="level2.limits?.length"
            class="list-disc pl-5 text-sm text-fg-secondary"
            data-level2="limits"
          >
            <li
              v-for="l in level2.limits"
              :key="l"
            >
              {{ l }}
            </li>
          </ul>
        </template>
        <p
          v-else-if="!testing"
          class="text-fg-secondary"
          data-level2="none"
        >
          {{ t("dependencies.level2.none") }}
        </p>
        <div>
          <Button
            variant="outline"
            :disabled="testing"
            data-action="test-current"
            @click="test({})"
          >
            {{ t("dependencies.level2.testCurrent") }}
          </Button>
        </div>
      </section>
    </template>
  </div>
</template>
