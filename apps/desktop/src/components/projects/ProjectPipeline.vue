<script setup lang="ts">
// Pipeline (UX S-08; §12.3; E21-01, owner decisions 2026-12-18): the project folder's
// pipeline.json as a graph or a list of the same model, with its findings. Arrow keys move
// between stages in both views, Enter opens the stage's details, Tidy up lays the graph out
// again. Nothing is edited or saved yet: editing comes with E21-02, the inspector's forms with
// E21-03 and Save (with the layout file) with E21-06.
import type { PipelineGetResult } from "@veltrix/ipc-types";
import { computed, defineAsyncComponent, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { handleKey } from "@/components/pipeline/keyboard";
import { autoLayout } from "@/components/pipeline/layout";
import { LIST_FIRST, type Positions, usePipelineModel } from "@/components/pipeline/model";
import ListView from "@/components/pipeline/ListView.vue";

// The graph library loads only when the graph is shown.
const GraphView = defineAsyncComponent(() => import("@/components/pipeline/GraphView.vue"));

const props = defineProps<{ projectId: string }>();
const { t } = useI18n();
const { announce } = useAnnouncer("pipeline");

const result = ref<PipelineGetResult>();
const error = ref<unknown>();
const model = usePipelineModel();
const view = ref<"graph" | "list">("graph");
const inspecting = ref<string | null>(null);
const graph = ref<{ fit(): void }>();

async function load() {
  try {
    const r = await engine.call("pipeline.get", {}, { project_id: props.projectId });
    result.value = r;
    error.value = undefined;
    model.load(r.pipeline, (r.layout?.nodes ?? null) as Positions | null, autoLayout);
    view.value = model.stages.value.length > LIST_FIRST ? "list" : "graph";
  } catch (e) {
    error.value = e;
  }
}
watch(() => props.projectId, () => void load(), { immediate: true });

watch(model.announcement, (a) => {
  if (a) announce(a);
});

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

function onKey(e: KeyboardEvent) {
  const done = handleKey(e, model, {
    inspect,
    close: () => {
      if (!inspecting.value) return false;
      inspecting.value = null;
      return true;
    },
  });
  if (done) e.preventDefault();
}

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
          />
          <ListView
            v-else
            :model="model"
            :type-label="typeLabel"
            @inspect="inspect"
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
            <dd>{{ inspected.dependsOn.map((d) => model.byId.value.get(d)?.name ?? d).join(", ") || t("pipeline.inspector.first") }}</dd>
          </dl>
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
  </div>
</template>
