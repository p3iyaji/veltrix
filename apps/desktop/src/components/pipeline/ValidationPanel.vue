<script setup lang="ts">
// The validation panel (UX S-08; Config Spec §7; E21-04, owner decisions 2026-12-19): the
// findings for the pipeline being edited (the draft's, from pipeline.validate, else the saved
// file's), errors first. Choosing one selects its stage, opens the inspector and focuses the
// field its pointer names; findings outside stages say which part of the pipeline they're in.
// A finding with an unambiguous fix offers Apply, saying what it will do: one at a time, each
// one undo step.
import type { PipelineValidateResult } from "@veltrix/ipc-types";
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import { FIX_KINDS, segments, type Fix } from "./model";

type Finding = PipelineValidateResult["findings"][number];

const props = defineProps<{
  findings: Finding[];
  /** The stage a pointer is in, by its place in pipeline.json. */
  stageAt: (index: number) => { id: string; name: string } | undefined;
}>();
const emit = defineEmits<{ choose: [finding: Finding]; apply: [finding: Finding] }>();
const { t } = useI18n();

const sorted = computed(() =>
  [...props.findings].sort((a, b) => (a.severity === b.severity ? 0 : a.severity === "error" ? -1 : 1)),
);

const PARTS: Record<string, string> = {
  get triggers() { return t("pipeline.panel.parts.triggers"); },
  get secrets() { return t("pipeline.panel.parts.secrets"); },
  get defaults() { return t("pipeline.panel.parts.defaults"); },
  get concurrency() { return t("pipeline.panel.parts.concurrency"); },
};

/** Where a finding is, in words: the stage and field, or the part of the pipeline. */
function where(f: Finding): string {
  const [top, index, ...rest] = segments(f.pointer);
  if (top === "stages" && index !== undefined) {
    const s = props.stageAt(Number(index));
    const field = rest.filter((r) => !/^\d+$/.test(r)).join(" › ");
    if (s) return field ? t("pipeline.panel.inStageField", { stage: s.name, field }) : t("pipeline.panel.inStage", { stage: s.name });
  }
  if (top && Object.hasOwn(PARTS, top)) return PARTS[top]!;
  return t("pipeline.panel.parts.pipeline");
}

/** What applying a finding's fix will do, or nothing when there's no fix that applies here. */
function fixLabel(f: Finding): string | undefined {
  const fix = f.fix as Fix | undefined;
  if (!fix || !(FIX_KINDS as readonly string[]).includes(fix.kind)) return undefined;
  const path = segments(fix.pointer);
  const field = path.filter((p) => p !== "-" && !/^\d+$/.test(p)).at(-1) ?? "";
  if (fix.kind === "rename") return t("pipeline.panel.fix.rename", { from: field, to: fix.to ?? "" });
  if (fix.kind === "replace") return t("pipeline.panel.fix.replace", { field, value: JSON.stringify(fix.value) });
  const name = (fix.value as { name?: unknown } | undefined)?.name ?? (Array.isArray(fix.value) ? (fix.value[0] as { name?: unknown })?.name : undefined);
  return typeof name === "string" ? t("pipeline.panel.fix.addNamed", { field, name }) : t("pipeline.panel.fix.add", { field });
}
</script>

<template>
  <section
    v-if="findings.length"
    class="flex flex-col gap-2 rounded-lg border border-border p-3"
    aria-labelledby="pipeline-panel"
    data-section="panel"
  >
    <h2
      id="pipeline-panel"
      class="text-sm font-semibold"
    >
      {{ t("pipeline.panel.title") }}
    </h2>
    <ul class="flex flex-col gap-1">
      <li
        v-for="(f, i) in sorted"
        :key="`${f.pointer}-${f.rule}-${i}`"
        class="flex flex-wrap items-baseline gap-2 text-sm"
        :data-finding="f.rule"
        :data-pointer="f.pointer"
      >
        <button
          type="button"
          class="flex min-w-0 flex-1 flex-wrap items-baseline gap-2 text-left hover:underline"
          :aria-label="t('pipeline.panel.item', { severity: f.severity === 'error' ? t('pipeline.panel.error') : t('pipeline.panel.warning'), rule: f.rule, message: f.message, where: where(f) })"
          data-action="choose-finding"
          @click="emit('choose', f)"
        >
          <span
            class="text-xs font-medium"
            :class="f.severity === 'error' ? 'text-danger' : 'text-fg-secondary'"
          >{{ f.severity === "error" ? t("pipeline.panel.error") : t("pipeline.panel.warning") }} {{ f.rule }}</span>
          <span>{{ f.message }}</span>
          <span class="text-xs text-fg-secondary">{{ where(f) }}</span>
        </button>
        <Button
          v-if="fixLabel(f)"
          size="sm"
          variant="outline"
          data-action="apply-fix"
          @click="emit('apply', f)"
        >
          {{ fixLabel(f) }}
        </Button>
      </li>
    </ul>
  </section>
</template>
