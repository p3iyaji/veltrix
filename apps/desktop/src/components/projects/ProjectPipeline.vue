<script setup lang="ts">
// Pipeline (UX S-08; §12.3; E21-01, E21-02, owner decisions 2026-12-18): the project folder's
// pipeline.json as a graph or a list of the same model, with its findings, edited as a draft:
// Add stage (A; its type chosen first), Delete, connecting stages (dragging in the graph, the
// Add dependency picker in the list and the details panel), Undo and Redo, with the same keys
// in both views. The draft is kept for the app's session per project; if pipeline.json changes
// on disk under it, the tab says so. The stage inspector (E21-03) edits every field; the draft
// is checked by the engine (pipeline.validate) after each edit, and its findings replace the
// saved file's. The validation panel (E21-04) lists them; choosing one goes to its stage and
// field, and fixes apply one at a time; stages show badges. Pipeline settings (E21-05) edit the
// name, concurrency, defaults, triggers and secret declarations, showing which secrets have a
// value in the vault. Save comes with E21-06.
import type { PipelineGetResult, PipelineValidateResult, SecretListResult } from "@veltrix/ipc-types";
import { computed, defineAsyncComponent, nextTick, ref, shallowRef, watch } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { handleKey } from "@/components/pipeline/keyboard";
import { autoLayout } from "@/components/pipeline/layout";
import { draftFor, LIST_FIRST, segments, STAGE_TYPES, type Fix, type Message, type Positions } from "@/components/pipeline/model";
import ListView from "@/components/pipeline/ListView.vue";
import PipelineSettings from "@/components/pipeline/PipelineSettings.vue";
import StageInspector from "@/components/pipeline/StageInspector.vue";
import ValidationPanel from "@/components/pipeline/ValidationPanel.vue";

// The graph library loads only when the graph is shown.
const GraphView = defineAsyncComponent(() => import("@/components/pipeline/GraphView.vue"));

const props = defineProps<{ projectId: string }>();
const { t } = useI18n();
const { announce, alert } = useAnnouncer("pipeline");

const result = ref<PipelineGetResult>();
const error = ref<unknown>();
const model = draftFor(props.projectId);
const view = ref<"graph" | "list">("graph");
const inspecting = ref<string | null>(null);
const graph = ref<{ fit(): void }>();
const editor = ref<HTMLElement>();
/** pipeline.json changed on disk while there's a draft. */
const changedOnDisk = ref(false);
/** The last refusal (a connection that isn't allowed), shown until the next edit. */
const refusal = ref<string>("");

/** The vault's pipeline secrets (names only), when they could be read. */
const vaultSecrets = ref<SecretListResult["secrets"]>();
async function loadSecrets() {
  try {
    vaultSecrets.value = (await engine.call("secret.list", { scope: "pipeline" }, { project_id: props.projectId })).secrets;
  } catch {
    vaultSecrets.value = undefined;
  }
}

async function load(discard = false) {
  void loadSecrets();
  try {
    const r = await engine.call("pipeline.get", {}, { project_id: props.projectId });
    result.value = r;
    error.value = undefined;
    if (model.loaded.value && model.dirty.value && !discard) {
      // Keep the draft; say so if the file it started from has changed.
      changedOnDisk.value = r.state !== "present" || !model.sameBase(r.pipeline);
      return;
    }
    changedOnDisk.value = false;
    if (r.state === "present") {
      model.load(r.pipeline, (r.layout?.nodes ?? null) as Positions | null, autoLayout);
      view.value = model.stages.value.length > LIST_FIRST ? "list" : "graph";
    }
  } catch (e) {
    error.value = e;
  }
}
void load();

function discard() {
  inspecting.value = null;
  refusal.value = "";
  void load(true);
  announce(t("pipeline.draft.discarded"));
}

/** What the editor says, in words. */
function words(m: Message): string {
  switch (m.code) {
    case "selected": {
      // Its findings too: the badge's text isn't read with the name.
      const id = model.selected.value;
      const c = id ? issues.value[id] : undefined;
      if (!c) return m.name;
      const counts = [
        c.errors ? t("pipeline.badge.errors", { count: c.errors }) : "",
        c.warnings ? t("pipeline.badge.warnings", { count: c.warnings }) : "",
      ].filter(Boolean).join(", ");
      return t("pipeline.say.selectedWithIssues", { name: m.name, issues: counts });
    }
    case "added": return t("pipeline.say.added", { id: m.id });
    case "deleted": return t("pipeline.say.deleted", { name: m.name });
    case "connected": return t("pipeline.say.connected", { from: m.from, to: m.to });
    case "disconnected": return t("pipeline.say.disconnected", { from: m.from, to: m.to });
    case "changed": return t("pipeline.say.changed", { id: m.id, field: m.field });
    case "renamed": return t("pipeline.say.renamed", { from: m.from, to: m.to });
    case "retyped":
      return m.dropped.length
        ? t("pipeline.say.retypedDropping", { id: m.id, type: typeLabel(m.type), fields: m.dropped.join(", ") })
        : t("pipeline.say.retyped", { id: m.id, type: typeLabel(m.type) });
    case "bad_id": return t("pipeline.refused.badId", { id: m.id });
    case "id_taken": return t("pipeline.refused.idTaken", { id: m.id });
    case "fixed": return t("pipeline.say.fixed", { rule: m.rule });
    case "changedPipeline": return t("pipeline.say.changedPipeline", { field: m.field });
    case "undone": return t("pipeline.say.undone", { what: words(m.what) });
    case "redone": return t("pipeline.say.redone", { what: words(m.what) });
    case "no_stage": return t("pipeline.refused.noStage");
    case "self": return t("pipeline.refused.self");
    case "duplicate": return t("pipeline.refused.duplicate", { from: m.from, to: m.to });
    case "loop": return t("pipeline.refused.loop", { from: m.from, to: m.to });
  }
}

watch(model.announcement, (a) => {
  if (!a) return;
  if (["no_stage", "self", "duplicate", "loop", "bad_id", "id_taken"].includes(a.code)) return;
  refusal.value = "";
  announce(words(a));
});

function refused(why: Message) {
  refusal.value = words(why);
  alert(refusal.value);
}

// ---- Checking the draft (E21-03) ----

/** The engine's findings for the draft, and the draft they're for. */
// Shallow: the draft must stay the same object to be compared with the model's.
const checked = shallowRef<{ for: unknown; result: PipelineValidateResult } | null>(null);
let timer: ReturnType<typeof setTimeout> | undefined;
watch(
  () => model.pipeline.value,
  (draft) => {
    clearTimeout(timer);
    if (!draft || !model.dirty.value) return;
    timer = setTimeout(async () => {
      try {
        const r = await engine.call("pipeline.validate", { pipeline: draft }, { project_id: props.projectId });
        if (model.pipeline.value === draft) checked.value = { for: draft, result: r };
      } catch {
        // The saved file's findings stay; the next edit tries again.
      }
    }, 300);
  },
  { immediate: true },
);
/** The draft's findings when it's been checked, else the saved file's. */
const draftChecked = computed(() => model.dirty.value && checked.value?.for === model.pipeline.value);
const shownFindings = computed(() =>
  draftChecked.value ? checked.value!.result.findings : model.dirty.value ? [] : (result.value?.findings ?? []),
);

// ---- The validation panel (E21-04) ----

type Finding = PipelineValidateResult["findings"][number];

/** The stage at `index` in the draft's pipeline.json. */
function stageAt(index: number) {
  const list = model.pipeline.value?.stages;
  const id = Array.isArray(list) ? (list[index] as { id?: unknown } | undefined)?.id : undefined;
  const s = typeof id === "string" ? model.byId.value.get(id) : undefined;
  return s ? { id: s.id, name: s.name } : undefined;
}

/** Errors and warnings per stage, for the badges. */
const issues = computed(() => {
  const out: Record<string, { errors: number; warnings: number }> = {};
  for (const f of shownFindings.value) {
    const [top, index] = segments(f.pointer);
    const s = top === "stages" && index !== undefined ? stageAt(Number(index)) : undefined;
    if (!s) continue;
    const c = (out[s.id] ??= { errors: 0, warnings: 0 });
    if (f.severity === "error") c.errors++;
    else c.warnings++;
  }
  return out;
});

/** The inspector field a stage pointer's path names (its `stage-field-…` id). */
const NESTED: Record<string, string> = {
  "targets/php": "target-php",
  "targets/node": "target-node",
  "approval/instructions": "instructions",
  "approval/self_approval": "self-approval",
  "when/status": "status",
  "when/branches": "branches",
  "when/events": "events",
  "when/paths_changed": "paths-changed",
  "retry/max": "retry-max",
  "retry/on": "retry-on",
  "resources/memory_mb": "memory",
  "resources/cpus": "cpus",
  "artifacts/produces": "produces",
  "artifacts/consumes": "consumes",
  "reports/junit": "junit",
  "reports/coverage": "coverage",
  "reports/audit": "audit",
};
/** For a whole group (`when`, `retry`…), its first field. */
const GROUP_FIRST: Record<string, string> = {
  when: "status",
  retry: "retry-max",
  resources: "memory",
  artifacts: "produces",
  reports: "junit",
  approval: "instructions",
  targets: "target-php",
};
function fieldFor(path: string[]): string | undefined {
  const [first, second, third] = path;
  if (!first) return undefined;
  if (first === "services" && second !== undefined) return `service-${second}-${third ?? "name"}`;
  const nested = second !== undefined ? NESTED[`${first}/${second}`] : undefined;
  if (nested) return nested;
  if (GROUP_FIRST[first]) return GROUP_FIRST[first];
  return first === "allow_failure" ? first : first.replace(/_/g, "-");
}

async function choose(f: Finding) {
  const [top, index, ...rest] = segments(f.pointer);
  const s = top === "stages" && index !== undefined ? stageAt(Number(index)) : undefined;
  if (!s) {
    const field = settingsFieldFor(segments(f.pointer));
    if (!field) {
      announce(t("pipeline.panel.noEditor"));
      return;
    }
    openSettings();
    await nextTick();
    const el =
      document.getElementById(field) ??
      document.querySelector<HTMLElement>(`[data-field="${field}"] :is(input, select, textarea, button)`) ??
      document.getElementById("pipeline-field-name");
    el?.focus();
    return;
  }
  inspect(s.id);
  await nextTick();
  const field = fieldFor(rest);
  const el =
    (field && document.getElementById(`stage-field-${field}`)) ||
    (field && document.querySelector<HTMLElement>(`[data-field="stage-field-${field}"] :is(input, select, textarea, button)`)) ||
    document.getElementById("stage-field-id");
  el?.focus();
}

function applyFix(f: Finding) {
  if (model.applyFix(f.fix as Fix, f.rule)) return;
  // The draft changed under the finding; the next check offers what fits now.
  refusal.value = t("pipeline.panel.fixStale");
  alert(refusal.value);
}

const errors = computed(() => shownFindings.value.filter((f) => f.severity === "error").length);
const warnings = computed(() => shownFindings.value.filter((f) => f.severity === "warning").length);

/** Each stage type's name; an unknown type shows as written. */
const TYPES: Record<string, string> = {
  get dependency_install() { return t("pipeline.types.dependency_install"); },
  get static_analysis() { return t("pipeline.types.static_analysis"); },
  get test() { return t("pipeline.types.test"); },
  get vulnerability_audit() { return t("pipeline.types.vulnerability_audit"); },
  get custom() { return t("pipeline.types.custom"); },
  get static_build() { return t("pipeline.types.static_build"); },
  get compatibility_check() { return t("pipeline.types.compatibility_check"); },
  get image_build() { return t("pipeline.types.image_build"); },
  get deployment() { return t("pipeline.types.deployment"); },
  get manual_approval() { return t("pipeline.types.manual_approval"); },
};

function typeLabel(type: string): string {
  return Object.hasOwn(TYPES, type) ? TYPES[type]! : type;
}

const inspected = computed(() => (inspecting.value ? model.byId.value.get(inspecting.value) : undefined));

function inspect(id: string) {
  model.select(id);
  inspecting.value = id;
  settingsOpen.value = false;
}

/** The Pipeline settings panel, in the inspector's place. */
const settingsOpen = ref(false);
function openSettings() {
  inspecting.value = null;
  settingsOpen.value = true;
}

/** The settings field a pipeline-level pointer names. */
function settingsFieldFor(path: string[]): string | undefined {
  const [top, a, b] = path;
  if (top === "name" || top === "description" || top === "concurrency") return `pipeline-field-${top}`;
  if (top === "defaults") {
    if (a === "resources") return b === "cpus" ? "pipeline-field-default-cpus" : "pipeline-field-default-memory";
    return a === "timeout" ? "pipeline-field-default-timeout" : "pipeline-field-default-image";
  }
  if (top === "triggers") return a === undefined ? "pipeline-new-trigger" : `trigger-${a}-${(b ?? "type").replace(/_/g, "-")}`;
  if (top === "secrets") return a === undefined ? "pipeline-add-secret" : `secret-${a}-${b === "description" ? "description" : "name"}`;
  return undefined;
}

// ---- Add stage ----

const choosing = ref(false);

function startAdd() {
  choosing.value = true;
}

async function add(type: string) {
  choosing.value = false;
  model.addStage(type, model.selected.value);
  await nextTick();
  editor.value?.focus();
}

function onKey(e: KeyboardEvent) {
  // Keys on the editor's own controls (buttons, pickers) are theirs.
  const target = e.target as HTMLElement | null;
  if (target && target !== e.currentTarget && target.closest("button, select, input, textarea, a")) return;
  const done = handleKey(e, model, {
    inspect,
    add: startAdd,
    close: () => {
      if (!inspecting.value) return false;
      inspecting.value = null;
      return true;
    },
  });
  if (done) e.preventDefault();
}

// The details panel follows a deleted stage away.
watch(
  () => model.stages.value,
  () => {
    if (inspecting.value && !model.byId.value.has(inspecting.value)) inspecting.value = null;
  },
);

function tidy() {
  model.tidy(autoLayout);
  graph.value?.fit();
  announce(t("pipeline.tidied"));
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <ErrorExplanation
      v-if="error"
      :error="error"
    />
    <p
      v-else-if="!result"
      class="text-fg-secondary"
    >
      {{ t("pipeline.loading") }}
    </p>
    <p
      v-else-if="result.state === 'missing'"
      class="text-fg-secondary"
      data-section="missing"
    >
      {{ t("pipeline.missing") }}
    </p>
    <template v-else>
      <div class="flex flex-wrap items-center justify-between gap-3">
        <p
          class="text-sm"
          data-section="findings"
        >
          <template v-if="result.state === 'unreadable'">
            {{ result.findings[0]?.message }}
          </template>
          <template v-else-if="model.dirty.value && !draftChecked">
            {{ t("pipeline.draft.checking") }}
          </template>
          <template v-else-if="errors || warnings">
            {{ t("pipeline.findings", { errors, warnings }) }}
          </template>
          <template v-else>
            {{ t("pipeline.valid") }}
          </template>
        </p>
        <div
          v-if="result.state === 'present'"
          class="flex gap-2"
        >
          <div
            role="group"
            :aria-label="t('pipeline.view.label')"
            class="flex gap-1"
          >
            <Button
              :variant="view === 'graph' ? 'default' : 'outline'"
              :aria-pressed="view === 'graph'"
              data-action="view-graph"
              @click="view = 'graph'"
            >
              {{ t("pipeline.view.graph") }}
            </Button>
            <Button
              :variant="view === 'list' ? 'default' : 'outline'"
              :aria-pressed="view === 'list'"
              data-action="view-list"
              @click="view = 'list'"
            >
              {{ t("pipeline.view.list") }}
            </Button>
          </div>
          <Button
            v-if="view === 'graph'"
            variant="outline"
            data-action="tidy"
            @click="tidy"
          >
            {{ t("pipeline.tidy") }}
          </Button>
        </div>
      </div>
      <div
        v-if="result.state === 'present'"
        class="flex flex-wrap items-center gap-2"
        role="toolbar"
        :aria-label="t('pipeline.edit.label')"
        data-section="toolbar"
      >
        <Button
          variant="outline"
          data-action="add-stage"
          @click="startAdd"
        >
          {{ t("pipeline.edit.add") }}
        </Button>
        <Button
          variant="outline"
          :disabled="!model.selected.value"
          data-action="delete-stage"
          @click="model.selected.value && model.removeStage(model.selected.value)"
        >
          {{ t("pipeline.edit.delete") }}
        </Button>
        <Button
          variant="outline"
          :aria-pressed="settingsOpen"
          data-action="open-settings"
          @click="settingsOpen ? (settingsOpen = false) : openSettings()"
        >
          {{ t("pipeline.settings.open") }}
        </Button>
        <Button
          variant="outline"
          :disabled="!model.canUndo.value"
          data-action="undo"
          @click="model.undo()"
        >
          {{ t("pipeline.edit.undo") }}
        </Button>
        <Button
          variant="outline"
          :disabled="!model.canRedo.value"
          data-action="redo"
          @click="model.redo()"
        >
          {{ t("pipeline.edit.redo") }}
        </Button>
        <span
          v-if="model.dirty.value"
          class="ml-auto flex items-center gap-2 text-sm"
          data-section="draft"
        >
          {{ t("pipeline.draft.unsaved") }}
          <Button
            variant="ghost"
            size="sm"
            data-action="discard"
            @click="discard"
          >
            {{ t("pipeline.draft.discard") }}
          </Button>
        </span>
      </div>
      <p
        v-if="changedOnDisk"
        class="text-sm text-danger"
        role="status"
        data-section="changed-on-disk"
      >
        {{ t("pipeline.draft.changedOnDisk") }}
      </p>
      <p
        v-if="refusal"
        class="text-sm text-danger"
        data-section="refusal"
      >
        {{ refusal }}
      </p>
      <p
        v-if="result.layout_note"
        class="text-sm text-fg-secondary"
        data-section="layout-note"
      >
        {{ t("pipeline.layoutIgnored") }}
      </p>

      <ValidationPanel
        v-if="result.state === 'present'"
        :findings="shownFindings"
        :stage-at="stageAt"
        @choose="choose"
        @apply="applyFix"
      />

      <div
        v-if="result.state === 'present'"
        class="flex min-h-96 gap-4"
      >
        <!-- One focusable region for both views: the editor's keys work in either. -->
        <section
          ref="editor"
          class="min-h-96 flex-1 rounded-lg border border-border p-2 focus-visible:outline-2"
          tabindex="0"
          :aria-label="t('pipeline.editor', { count: model.stages.value.length })"
          aria-describedby="pipeline-keys"
          data-section="editor"
          @keydown="onKey"
        >
          <p
            id="pipeline-keys"
            class="sr-only"
          >
            {{ t("pipeline.keys") }}
          </p>
          <GraphView
            v-if="view === 'graph'"
            ref="graph"
            :model="model"
            :type-label="typeLabel"
            :issues="issues"
            @inspect="inspect"
            @refused="refused"
          />
          <ListView
            v-else
            :model="model"
            :type-label="typeLabel"
            :issues="issues"
            @inspect="inspect"
            @refused="refused"
          />
        </section>
        <PipelineSettings
          v-if="settingsOpen"
          :model="model"
          :findings="shownFindings"
          :vault="vaultSecrets"
          @close="settingsOpen = false"
        />
        <StageInspector
          v-else-if="inspected"
          :model="model"
          :stage-id="inspected.id"
          :findings="shownFindings"
          :type-label="typeLabel"
          @refused="refused"
          @renamed="(to) => (inspecting = to)"
          @close="inspecting = null"
        />
      </div>
    </template>

    <Dialog v-model:open="choosing">
      <DialogContent data-section="type-picker">
        <DialogHeader>
          <DialogTitle>{{ t("pipeline.add.title") }}</DialogTitle>
          <DialogDescription>
            {{ model.selected.value
              ? t("pipeline.add.after", { name: model.byId.value.get(model.selected.value)?.name ?? model.selected.value })
              : t("pipeline.add.first") }}
          </DialogDescription>
        </DialogHeader>
        <ul class="grid grid-cols-2 gap-2">
          <li
            v-for="type in STAGE_TYPES"
            :key="type"
          >
            <Button
              variant="outline"
              class="w-full justify-start"
              :data-type="type"
              @click="add(type)"
            >
              {{ typeLabel(type) }}
            </Button>
          </li>
        </ul>
      </DialogContent>
    </Dialog>
  </div>
</template>
