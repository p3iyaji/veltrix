<script setup lang="ts">
// Project overview (UX S-06, W-3; E11-03, owner decisions 2026-12-09): the frame the later
// stories fill in. A header with the project's mode; its one next action (UX P1), without a
// button when the step isn't available yet; a Git summary; and the sections whose data comes
// later, each saying so plainly: stack (E14), environments and readiness
// (deploys), recent runs (E20). The configuration card shows the engine's check of .veltrix/
// (E13-05). The Settings tab (E11-04) shares the header.
import type { ProjectGetResult } from "@veltrix/ipc-types";
import { CircleCheck, CircleX, GitBranch, ShieldAlert } from "@lucide/vue";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRoute, useRouter } from "vue-router";
import EnvironmentDetail from "@/components/projects/EnvironmentDetail.vue";
import ProjectDependencies from "@/components/projects/ProjectDependencies.vue";
import ProjectEnvironments from "@/components/projects/ProjectEnvironments.vue";
import ProjectReleases from "@/components/projects/ProjectReleases.vue";
import ReleaseRecord from "@/components/projects/ReleaseRecord.vue";
import ProjectPipeline from "@/components/projects/ProjectPipeline.vue";
import ProjectRun from "@/components/projects/ProjectRun.vue";
import ProjectRuns from "@/components/projects/ProjectRuns.vue";
import ProjectSettings from "@/components/projects/ProjectSettings.vue";
import TrustPrompt from "@/components/projects/TrustPrompt.vue";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import NextActionCard from "@/components/veltrix/NextActionCard.vue";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { useMode } from "@/composables/useMode";
import { engine } from "@/ipc";
import { toastError } from "@/lib/errors";
import { fullTime, timeAgo } from "@/lib/time";
import { useEngineStore } from "@/stores/engine";
import { useProjectsStore, type TrustInspection } from "@/stores/projects";

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const engineStore = useEngineStore();
const projects = useProjectsStore();

const id = computed(() => String(route.params.projectId ?? ""));
const overview = ref<ProjectGetResult>();
const error = ref<unknown>();
const asking = ref<TrustInspection>();

async function load() {
  if (!id.value || engineStore.status.state !== "connected") return;
  try {
    overview.value = await engine.call("project.get", {}, { project_id: id.value });
    error.value = undefined;
  } catch (e) {
    error.value = e;
  }
}
watch(
  () => [id.value, engineStore.connections] as const,
  () => void load(),
  { immediate: true },
);

const project = computed(() => overview.value?.project);
const git = computed(() => (overview.value?.git.state === "ready" ? overview.value.git : undefined));
// The configuration check (E13-05): errors first, then warnings, each in the engine's order.
const config = computed(() => overview.value?.config ?? { state: "missing" as const });
const sortedFindings = computed(() => {
  const c = config.value;
  if (c.state === "missing") return [];
  return [...c.findings].sort((a, b) => Number(a.severity === "warning") - Number(b.severity === "warning"));
});
/** Where a finding is: the file, and the field inside it when there is one. */
function place(f: { file: string; pointer: string }) {
  return f.pointer ? `${f.file} ${f.pointer}` : f.file;
}
const gitProblem = computed(() => (overview.value?.git.state === "unavailable" ? overview.value.git : undefined));

// The project's mode (FR-15 rule 3): its own, or following Settings › Mode.
const mode = useMode(id);
const modeChoice = computed({
  get: () => (mode.source.value === "project" ? mode.mode.value : "follow"),
  set: (v: string) => {
    const change = v === "follow" ? mode.follow() : mode.set(v as "guided" | "advanced");
    change.catch((e: unknown) => toastError(e, t("project.mode.failed")));
  },
});

const TABS = [
  { name: "project", get label() { return t("project.tabs.overview"); } },
  { name: "project-pipeline", get label() { return t("project.tabs.pipeline"); } },
  { name: "project-runs", get label() { return t("project.tabs.runs"); } },
  { name: "project-releases", get label() { return t("project.tabs.releases"); } },
  { name: "project-environments", get label() { return t("project.tabs.environments"); } },
  { name: "project-dependencies", get label() { return t("project.tabs.dependencies"); } },
  { name: "project-settings", get label() { return t("project.tabs.settings"); } },
] as const;

const MODES = [
  { value: "follow", get label() { return t("project.mode.follow"); } },
  { value: "guided", get label() { return t("project.mode.guided"); } },
  { value: "advanced", get label() { return t("project.mode.advanced"); } },
] as const;

/** Each next action's words; `action` only for those that can be done now. */
const NEXT = {
  review_trust: {
    get title() { return t("project.next.review_trust.title"); },
    get description() { return t("project.next.review_trust.description"); },
    get action() { return t("project.next.review_trust.action"); },
  },
  analyse: {
    get title() { return t("project.next.analyse.title"); },
    get description() { return t("project.next.analyse.description"); },
    get action() { return t("project.next.analyse.action"); },
  },
  review_discovery: {
    get title() { return t("project.next.review_discovery.title"); },
    get description() { return t("project.next.review_discovery.description"); },
    get action() { return t("project.next.review_discovery.action"); },
  },
  write_files: {
    get title() { return t("project.next.write_files.title"); },
    get description() { return t("project.next.write_files.description"); },
    get action() { return t("project.next.write_files.action"); },
  },
} as const;

const next = computed(() => {
  const n = overview.value?.next_action;
  if (!n) return undefined;
  const words = NEXT[n.id];
  return { title: words.title, description: words.description, action: n.available ? words.action : undefined };
});

async function act() {
  const n = overview.value?.next_action?.id;
  if (!project.value || !n) return;
  try {
    if (n === "review_trust") {
      asking.value = await projects.inspect(project.value.repository);
      return;
    }
    // Discovery (E14) analyses the project; the guided review shows the result (E17-01).
    if (n === "write_files") {
      await router.push({ name: "files-review", params: { projectId: id.value } });
      return;
    }
    if (n === "analyse") await engine.call("discovery.run", {}, { project_id: id.value });
    await router.push({ name: "discovery-review", params: { projectId: id.value } });
  } catch (e) {
    toastError(e, n === "review_trust" ? t("projects.trust.failed") : t("discovery.analyseFailed"));
  }
}

function trustDone() {
  asking.value = undefined;
  void load();
}
</script>

<template>
  <div class="flex max-w-5xl flex-col gap-6 p-10">
    <p
      v-if="engineStore.level === 'outside'"
      role="note"
      class="rounded-lg bg-info-bg px-4 py-3"
    >
      {{ t("activity.outside") }}
    </p>
    <p
      v-else-if="engineStore.status.state !== 'connected' || (!overview && !error)"
      role="status"
      class="text-fg-secondary"
    >
      {{ t("settings.page.waiting") }}
    </p>
    <ErrorExplanation
      v-else-if="error && !overview"
      :error="error"
    />
    <template v-else-if="project && overview">
      <header class="flex flex-wrap items-start justify-between gap-4">
        <div class="flex min-w-0 flex-col gap-1">
          <div class="flex flex-wrap items-center gap-2">
            <h1
              class="truncate text-2xl"
              data-user-text
            >
              {{ project.name }}
            </h1>
            <span
              v-if="project.git_trust === 'untrusted'"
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
              v-if="project.status === 'archived'"
              class="rounded-full bg-neutral-bg px-2 py-0.5 text-sm text-neutral"
            >{{ t("project.archived") }}</span>
          </div>
          <span class="truncate font-mono text-sm text-fg-secondary">{{ project.path }}</span>
        </div>
        <div class="flex items-center gap-3">
          <span
            id="project-mode"
            class="text-sm text-fg-secondary"
          >{{ t("project.mode.label") }}</span>
          <RadioGroup
            v-model="modeChoice"
            class="flex gap-3"
            aria-labelledby="project-mode"
            data-project="mode"
          >
            <label
              v-for="option in MODES"
              :key="option.value"
              :for="`project-mode-${option.value}`"
              class="flex cursor-pointer items-center gap-1.5 text-sm"
            >
              <RadioGroupItem
                :id="`project-mode-${option.value}`"
                :value="option.value"
              />
              {{ option.label }}
            </label>
          </RadioGroup>
        </div>
      </header>

      <nav
        :aria-label="t('project.tabs.label')"
        class="flex gap-1 border-b border-border"
      >
        <RouterLink
          v-for="tab in TABS"
          :key="tab.name"
          :to="{ name: tab.name, params: { projectId: id } }"
          :aria-current="route.name === tab.name ? 'page' : undefined"
          :class="route.name === tab.name ? 'border-fg font-semibold text-fg' : 'border-transparent text-fg-secondary hover:text-fg'"
          class="-mb-px border-b-2 px-3 py-2 text-sm"
          :data-tab="tab.name"
        >
          {{ tab.label }}
        </RouterLink>
      </nav>

      <template v-if="route.name === 'project'">
        <p data-section="stack">
          <span
            v-if="project.stack.framework || project.stack.language"
            class="font-mono"
          >{{ project.stack.framework ?? project.stack.language }}</span>
          <span
            v-else
            class="text-fg-secondary"
          >{{ t("project.stack.none") }}</span>
        </p>

        <NextActionCard
          v-if="next"
          :title="next.title"
          :description="next.description"
          :action-label="next.action"
          data-section="next"
          @action="act"
        />

        <div class="grid gap-4 md:grid-cols-2">
          <section
            class="flex flex-col gap-2 rounded-lg border border-border p-5"
            aria-labelledby="project-code"
            data-section="git"
          >
            <h2
              id="project-code"
              class="text-md font-medium"
            >
              {{ t("project.git.title") }}
            </h2>
            <template v-if="git">
              <p class="flex items-center gap-2">
                <GitBranch
                  class="size-4 text-fg-secondary"
                  aria-hidden="true"
                />
                <span
                  v-if="git.branch"
                  class="font-mono"
                >{{ git.branch }}</span>
                <span v-else>{{ t("project.git.detached") }}</span>
                <span
                  v-if="git.upstream && (git.ahead || git.behind)"
                  class="text-sm text-fg-secondary"
                >{{ t("project.git.aheadBehind", { ahead: git.ahead, behind: git.behind }) }}</span>
              </p>
              <p
                v-if="git.commit"
                class="flex min-w-0 flex-wrap items-baseline gap-x-2 text-sm"
              >
                <span
                  class="truncate"
                  data-user-text
                >{{ git.commit.subject }}</span>
                <span class="font-mono text-fg-secondary">{{ git.commit.sha.slice(0, 7) }}</span>
                <time
                  :datetime="git.commit.committed_at"
                  :title="fullTime(new Date(git.commit.committed_at))"
                  class="text-fg-secondary"
                >{{ timeAgo(new Date(git.commit.committed_at)) }}</time>
              </p>
              <p
                v-else
                class="text-sm text-fg-secondary"
              >
                {{ t("project.git.noCommits") }}
              </p>
              <p
                class="text-sm"
                data-git="changes"
              >
                {{ t("project.git.changes", { count: git.changes }) }}
              </p>
            </template>
            <p
              v-else-if="gitProblem"
              class="text-sm text-fg-secondary"
            >
              {{ t("project.git.unavailable") }}
            </p>
          </section>

          <section
            class="flex flex-col gap-2 rounded-lg border border-border p-5"
            aria-labelledby="project-config"
            data-section="config"
          >
            <h2
              id="project-config"
              class="text-md font-medium"
            >
              {{ t("project.config.title") }}
            </h2>
            <p
              v-if="config.state === 'missing'"
              class="text-sm text-fg-secondary"
            >
              {{ t("project.config.missing") }}
            </p>
            <template v-else>
              <p
                class="flex items-center gap-2 text-sm"
                data-config="state"
              >
                <CircleCheck
                  v-if="config.state === 'valid'"
                  class="size-4 text-success"
                  aria-hidden="true"
                />
                <CircleX
                  v-else
                  class="size-4 text-danger"
                  aria-hidden="true"
                />
                <span :class="{ 'font-medium': config.state === 'invalid' }">
                  {{ config.state === "valid" ? t("project.config.valid") : t("project.config.invalid") }}
                </span>
              </p>
              <p
                v-if="config.state === 'invalid'"
                class="text-sm"
              >
                {{ t("project.config.blocked", { count: config.errors }) }}
              </p>
              <p
                v-else-if="config.warnings"
                class="text-sm text-fg-secondary"
              >
                {{ t("project.config.warnings", { count: config.warnings }) }}
              </p>
              <ul
                v-if="config.findings.length"
                class="flex flex-col gap-2 text-sm"
                data-config="findings"
              >
                <li
                  v-for="(f, i) in sortedFindings"
                  :key="i"
                  class="flex flex-col gap-0.5"
                  :data-severity="f.severity"
                >
                  <span class="flex flex-wrap items-baseline gap-x-2">
                    <span :class="f.severity === 'error' ? 'font-medium text-danger' : 'font-medium text-warning'">
                      {{ f.severity === "error" ? t("project.config.error") : t("project.config.warning") }}
                    </span>
                    <span
                      class="font-mono text-fg-secondary"
                      data-user-text
                    >{{ place(f) }}</span>
                  </span>
                  <span data-user-text>{{ f.message }}</span>
                </li>
              </ul>
              <div
                v-if="config.review?.needed"
                class="flex flex-col items-start gap-2 rounded-md bg-warning-bg px-3 py-2 text-sm"
                data-config="review"
              >
                <p>
                  {{ config.review.first ? t("project.config.reviewFirst") : t("project.config.reviewNeeded", { count: config.review.changes }) }}
                </p>
                <RouterLink
                  :to="{ name: 'config-review', params: { projectId: id } }"
                  class="font-medium underline"
                >
                  {{ t("project.config.review") }}
                </RouterLink>
              </div>
              <p
                v-if="config.not_checked.length"
                class="text-sm text-fg-secondary"
                data-config="not-checked"
              >
                {{ t("project.config.notChecked", { count: config.not_checked.length }) }}
              </p>
            </template>
          </section>

          <section
            class="flex flex-col gap-2 rounded-lg border border-border p-5"
            aria-labelledby="project-environments"
            data-section="environments"
          >
            <h2
              id="project-environments"
              class="text-md font-medium"
            >
              {{ t("project.environments.title") }}
            </h2>
            <ul
              v-if="project.environments.length"
              class="flex flex-wrap gap-2 font-mono text-sm"
            >
              <li
                v-for="e in project.environments"
                :key="e.name"
              >
                {{ e.name }}
              </li>
            </ul>
            <p
              v-else
              class="text-sm text-fg-secondary"
            >
              {{ t("project.environments.none") }}
            </p>
          </section>

          <section
            class="flex flex-col gap-2 rounded-lg border border-border p-5"
            aria-labelledby="project-readiness"
            data-section="readiness"
          >
            <h2
              id="project-readiness"
              class="text-md font-medium"
            >
              {{ t("project.readiness.title") }}
            </h2>
            <p class="text-sm text-fg-secondary">
              {{ t("project.readiness.none") }}
            </p>
          </section>

          <section
            class="flex flex-col gap-2 rounded-lg border border-border p-5 md:col-span-2"
            aria-labelledby="project-runs"
            data-section="runs"
          >
            <h2
              id="project-runs"
              class="text-md font-medium"
            >
              {{ t("project.runs.title") }}
            </h2>
            <p class="text-sm text-fg-secondary">
              {{ t("project.runs.none") }}
            </p>
          </section>
        </div>
      </template>
      <ProjectPipeline
        v-else-if="route.name === 'project-pipeline'"
        :key="id"
        :project-id="id"
      />
      <ProjectRun
        v-else-if="route.name === 'project-run'"
        :key="`${id}-${route.params.number}`"
        :project-id="id"
        :number="Number(route.params.number)"
      />
      <ProjectRuns
        v-else-if="route.name === 'project-runs'"
        :key="id"
        :project-id="id"
        :uncommitted="git?.changes"
      />
      <ProjectReleases
        v-else-if="route.name === 'project-releases'"
        :key="id"
        :project-id="id"
      />
      <ReleaseRecord
        v-else-if="route.name === 'project-release'"
        :key="`${id}-${route.params.rid}`"
        :project-id="id"
        :rid="String(route.params.rid)"
      />
      <ProjectEnvironments
        v-else-if="route.name === 'project-environments'"
        :key="id"
        :project-id="id"
      />
      <EnvironmentDetail
        v-else-if="route.name === 'project-environment'"
        :key="`${id}-${route.params.name}`"
        :project-id="id"
        :name="String(route.params.name)"
      />
      <ProjectDependencies
        v-else-if="route.name === 'project-dependencies'"
        :project-id="id"
      />
      <ProjectSettings
        v-else
        :project="project"
        @changed="load"
      />

      <TrustPrompt
        :inspection="asking"
        @done="trustDone"
      />
    </template>
  </div>
</template>
