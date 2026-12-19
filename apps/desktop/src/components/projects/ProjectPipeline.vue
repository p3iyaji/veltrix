<script setup lang="ts">
// Pipeline (UX S-08; §12.3; E21-01, E21-02, owner decisions 2026-12-18): the project folder's
// pipeline.json as a graph or a list of the same model, with its findings, edited as a draft:
// Add stage (A; its type chosen first), Delete, connecting stages (dragging in the graph, the
// Add dependency picker in the list and the details panel), Undo and Redo, with the same keys
// in both views. The draft is kept for the app's session per project; if pipeline.json changes
// on disk under it, the tab says so. Save comes with E21-06, the inspector's forms with E21-03.
import type { PipelineGetResult } from "@veltrix/ipc-types";
import { computed, defineAsyncComponent, nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { handleKey } from "@/components/pipeline/keyboard";
import { autoLayout } from "@/components/pipeline/layout";
import { draftFor, LIST_FIRST, STAGE_TYPES, type Message, type Positions } from "@/components/pipeline/model";
import ListView from "@/components/pipeline/ListView.vue";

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

async function load(discard = false) {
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
    case "selected": return m.name;
    case "added": return t("pipeline.say.added", { id: m.id });
    case "deleted": return t("pipeline.say.deleted", { name: m.name });
    case "connected": return t("pipeline.say.connected", { from: m.from, to: m.to });
    case "disconnected": return t("pipeline.say.disconnected", { from: m.from, to: m.to });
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
  if (["no_stage", "self", "duplicate", "loop"].includes(a.code)) return;
  refusal.value = "";
  announce(words(a));
});

function refused(why: Message) {
  refusal.value = words(why);
  alert(refusal.value);
}

const errors = computed(() => (result.value?.findings ?? []).filter((f) => f.severity === "error").length);
const warnings = computed(() => (result.value?.findings ?? []).filter((f) => f.severity === "warning").length);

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

// ---- Details panel: dependencies by keyboard ----

const detailPick = ref("");
const detailCandidates = computed(() =>
  inspecting.value ? model.ordered.value.filter((s) => !model.cannotConnect(s.id, inspecting.value!)) : [],
);
function detailAdd() {
  if (!inspecting.value || !detailPick.value) return;
  const why = model.connect(detailPick.value, inspecting.value);
  if (why) refused(why);
  detailPick.value = "";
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
          <template v-else-if="errors || warnings">
            {{ t("pipeline.findings", { errors, warnings }) }}
          </template>
          <template v-else>
            {{ t("pipeline.valid") }}
          </template>
          <template v-if="model.dirty.value">
            {{ t("pipeline.draft.findingsOfFile") }}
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

      <ul
        v-if="result.findings.length && result.state === 'present'"
        class="flex flex-col gap-1 text-sm"
        data-section="finding-list"
      >
        <li
          v-for="(f, i) in result.findings"
          :key="i"
          :data-finding="f.rule"
        >
          <span :class="f.severity === 'error' ? 'text-danger' : 'text-fg-secondary'">{{ f.rule }}</span>
          {{ f.message }}
          <code
            v-if="f.pointer"
            class="text-xs"
          >{{ f.pointer }}</code>
        </li>
      </ul>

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
            @inspect="inspect"
            @refused="refused"
          />
          <ListView
            v-else
            :model="model"
            :type-label="typeLabel"
            @inspect="inspect"
            @refused="refused"
          />
        </section>
        <aside
          v-if="inspected"
          class="flex w-72 flex-col gap-2 rounded-lg border border-border p-4"
          aria-labelledby="pipeline-inspector"
          data-section="inspector"
        >
          <h2
            id="pipeline-inspector"
            class="text-md font-medium"
          >
            {{ inspected.name }}
          </h2>
          <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-sm">
            <dt class="text-fg-secondary">
              {{ t("pipeline.inspector.id") }}
            </dt>
            <dd><code>{{ inspected.id }}</code></dd>
            <dt class="text-fg-secondary">
              {{ t("pipeline.inspector.type") }}
            </dt>
            <dd>{{ typeLabel(inspected.type) }}</dd>
            <dt class="text-fg-secondary">
              {{ t("pipeline.inspector.after") }}
            </dt>
            <dd>
              <span v-if="!inspected.dependsOn.length">{{ t("pipeline.inspector.first") }}</span>
              <ul
                v-else
                class="flex flex-col gap-1"
              >
                <li
                  v-for="d in inspected.dependsOn"
                  :key="d"
                  class="flex items-center justify-between gap-2"
                  :data-inspector-dependency="d"
                >
                  {{ model.byId.value.get(d)?.name ?? d }}
                  <Button
                    variant="ghost"
                    size="sm"
                    :aria-label="t('pipeline.list.removeDependency', { stage: inspected.name, dependency: model.byId.value.get(d)?.name ?? d })"
                    data-action="inspector-remove-dependency"
                    @click="model.disconnect(d, inspected.id)"
                  >
                    {{ t("pipeline.inspector.remove") }}
                  </Button>
                </li>
              </ul>
            </dd>
          </dl>
          <div class="flex items-center gap-2">
            <label
              for="pipeline-inspector-pick"
              class="sr-only"
            >{{ t("pipeline.list.pickLabel", { stage: inspected.name }) }}</label>
            <select
              id="pipeline-inspector-pick"
              v-model="detailPick"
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
                v-for="c in detailCandidates"
                :key="c.id"
                :value="c.id"
              >
                {{ c.name }}
              </option>
            </select>
            <Button
              size="sm"
              :disabled="!detailPick"
              data-action="inspector-add-dependency"
              @click="detailAdd"
            >
              {{ t("pipeline.list.add") }}
            </Button>
          </div>
          <Button
            variant="outline"
            data-action="inspector-delete"
            @click="model.removeStage(inspected.id)"
          >
            {{ t("pipeline.edit.delete") }}
          </Button>
          <p class="text-xs text-fg-secondary">
            {{ t("pipeline.inspector.later") }}
          </p>
          <Button
            variant="outline"
            data-action="close-inspector"
            @click="inspecting = null"
          >
            {{ t("pipeline.inspector.close") }}
          </Button>
        </aside>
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
