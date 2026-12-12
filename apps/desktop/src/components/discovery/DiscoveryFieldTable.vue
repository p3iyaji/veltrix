<script setup lang="ts">
// The advanced discovery review's field table (UX S-05; Discovery Spec §15; E17-02, owner
// decisions 2026-12-10): every field with its value, provenance and confidence. "Why?" opens the
// evidence (file and line, the detector and version that read it), the other candidates and the
// reasons it asks; "Edit" opens an editor for its type. Edits stay in the page until saved.
import type { DiscoveryProfileGetResult } from "@veltrix/ipc-types";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import EvidenceLink from "@/components/veltrix/EvidenceLink.vue";
import { editText, editorFor, parseEdit, selectOptions, words, type Editor, type Field } from "@/lib/discovery";

const props = defineProps<{
  profile: DiscoveryProfileGetResult;
  /** Field → its edited value. */
  edits: Record<string, unknown>;
  /** Asked fields still without an answer. */
  missing: string[];
}>();
const emit = defineEmits<{ edit: [field: string, value: unknown]; revert: [field: string] }>();

const { t } = useI18n();
const rows = computed(() =>
  Object.keys(props.profile.fields)
    .sort()
    .map((k) => ({ field: k, f: props.profile.fields[k]! })),
);
const asked = computed(() => new Set(props.profile.requires_confirmation));
const why = ref<string>();
const editing = ref<{ field: string; editor: Editor; text: string; error?: string }>();

const PROVENANCE: Record<Field["provenance"], () => string> = {
  detected: () => t("discovery.table.provenance.detected"),
  inferred: () => t("discovery.table.provenance.inferred"),
  default: () => t("discovery.table.provenance.default"),
  user: () => t("discovery.table.provenance.user"),
};
const CONFIDENCE: Record<Field["confidence"], () => string> = {
  high: () => t("discovery.table.confidence.high"),
  medium: () => t("discovery.table.confidence.medium"),
  low: () => t("discovery.table.confidence.low"),
};

function value(field: string, f: Field): unknown {
  return field in props.edits ? props.edits[field] : (f.value as unknown);
}

function startEdit(field: string, f: Field) {
  const editor = editorFor(field, f);
  const text = editor === "select" ? selectIndex(field, f) : editText(editor, value(field, f));
  editing.value = { field, editor, text };
  why.value = undefined;
}

function apply() {
  const e = editing.value;
  if (!e) return;
  if (e.editor === "select") {
    const options = selectOptions(e.field, props.profile.fields[e.field]!);
    const chosen = options[Number(e.text)];
    emit("edit", e.field, chosen ? chosen.value : null);
    editing.value = undefined;
    return;
  }
  const parsed = parseEdit(e.editor, e.text);
  if ("error" in parsed) {
    e.error = parsed.error === "json" ? t("discovery.table.badJson") : t("discovery.table.badNumber");
    return;
  }
  emit("edit", e.field, parsed.value);
  editing.value = undefined;
}

/** The select's starting choice: the current value's position, or "" for none. */
function selectIndex(field: string, f: Field): string {
  const v = JSON.stringify(value(field, f));
  const i = selectOptions(field, f).findIndex((o) => JSON.stringify(o.value) === v);
  return i < 0 ? "" : String(i);
}
</script>

<template>
  <table class="w-full border-collapse text-sm">
    <caption class="sr-only">
      {{ t("discovery.table.caption") }}
    </caption>
    <thead>
      <tr class="border-b border-border text-left text-fg-secondary">
        <th
          scope="col"
          class="py-2 pr-3 font-medium"
        >
          {{ t("discovery.table.field") }}
        </th>
        <th
          scope="col"
          class="py-2 pr-3 font-medium"
        >
          {{ t("discovery.table.value") }}
        </th>
        <th
          scope="col"
          class="py-2 pr-3 font-medium"
        >
          {{ t("discovery.table.source") }}
        </th>
        <th
          scope="col"
          class="py-2 pr-3 font-medium"
        >
          {{ t("discovery.table.confidenceTitle") }}
        </th>
        <th
          scope="col"
          class="py-2 font-medium"
        >
          <span class="sr-only">{{ t("discovery.table.actions") }}</span>
        </th>
      </tr>
    </thead>
    <tbody>
      <template
        v-for="r in rows"
        :key="r.field"
      >
        <tr
          class="border-b border-border align-top"
          :data-row="r.field"
          :data-missing="missing.includes(r.field) || undefined"
        >
          <th
            scope="row"
            class="py-2 pr-3 text-left font-mono font-normal"
          >
            {{ r.field }}
            <span
              v-if="missing.includes(r.field)"
              class="ml-1 rounded-sm bg-danger-bg px-1 text-xs text-danger"
              data-flag="missing"
            >{{ t("discovery.table.missing") }}</span>
            <span
              v-else-if="asked.has(r.field)"
              class="ml-1 rounded-sm bg-warning-bg px-1 text-xs text-warning"
              data-flag="asked"
            >{{ t("discovery.table.asked") }}</span>
            <span
              v-if="r.field in edits"
              class="ml-1 rounded-sm bg-info-bg px-1 text-xs"
              data-flag="edited"
            >{{ t("discovery.table.edited") }}</span>
          </th>
          <td
            class="py-2 pr-3 font-mono break-all"
            data-value
          >
            {{ words(value(r.field, r.f)) || t("discovery.table.empty") }}
          </td>
          <td class="py-2 pr-3">
            {{ r.field in edits ? PROVENANCE.user() : PROVENANCE[r.f.provenance]() }}
          </td>
          <td class="py-2 pr-3">
            {{ CONFIDENCE[r.f.confidence]() }}
          </td>
          <td class="flex justify-end gap-1 py-1">
            <Button
              variant="ghost"
              size="sm"
              :aria-expanded="why === r.field"
              :aria-label="t('discovery.table.whyFor', { field: r.field })"
              @click="why = why === r.field ? undefined : r.field; editing = undefined"
            >
              {{ t("discovery.table.why") }}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              :aria-label="t('discovery.table.editFor', { field: r.field })"
              @click="startEdit(r.field, r.f)"
            >
              {{ t("discovery.table.edit") }}
            </Button>
            <Button
              v-if="r.field in edits"
              variant="ghost"
              size="sm"
              :aria-label="t('discovery.table.revertFor', { field: r.field })"
              @click="emit('revert', r.field)"
            >
              {{ t("discovery.table.revert") }}
            </Button>
          </td>
        </tr>
        <tr
          v-if="why === r.field"
          :data-why="r.field"
        >
          <td
            colspan="5"
            class="bg-control px-4 py-3"
          >
            <p
              v-if="!r.f.because.length && !r.f.candidates.length && !r.f.reasons.length"
              class="text-fg-secondary"
            >
              {{ t("discovery.table.noEvidence") }}
            </p>
            <ul
              v-if="r.f.because.length"
              class="flex flex-col gap-1"
            >
              <li
                v-for="(b, i) in r.f.because"
                :key="i"
                class="flex flex-wrap items-center gap-2"
              >
                <EvidenceLink
                  v-if="b.source.file"
                  :path="b.source.file"
                  :line="b.source.line ?? undefined"
                />
                <code
                  v-if="b.source.pointer"
                  class="text-xs"
                >{{ b.source.pointer }}</code>
                <span class="text-xs text-fg-secondary">{{ t("discovery.table.rule", { rule: b.detector }) }}</span>
              </li>
            </ul>
            <div
              v-if="r.f.candidates.length"
              class="mt-2"
            >
              <p class="font-medium">
                {{ t("discovery.table.candidates") }}
              </p>
              <ul class="flex flex-col gap-1">
                <li
                  v-for="(c, i) in r.f.candidates"
                  :key="i"
                  class="flex flex-wrap items-center gap-2"
                >
                  <span class="font-mono">{{ words(c.value) }}</span>
                  <EvidenceLink
                    v-for="(b, j) in c.because.filter((x) => x.source.file)"
                    :key="j"
                    :path="b.source.file!"
                    :line="b.source.line ?? undefined"
                  />
                  <span
                    v-for="rule in [...new Set(c.because.map((x) => x.detector))]"
                    :key="rule"
                    class="text-xs text-fg-secondary"
                  >{{ t("discovery.table.rule", { rule }) }}</span>
                </li>
              </ul>
            </div>
            <ul
              v-if="r.f.reasons.length"
              class="mt-2 list-disc pl-5 text-fg-secondary"
            >
              <li
                v-for="reason in r.f.reasons"
                :key="reason"
              >
                {{ reason }}
              </li>
            </ul>
          </td>
        </tr>
        <tr
          v-if="editing?.field === r.field"
          :data-editor="r.field"
        >
          <td
            colspan="5"
            class="bg-control px-4 py-3"
          >
            <label
              :for="`edit-${r.field}`"
              class="mb-1 block font-medium"
            >{{ t("discovery.table.editLabel", { field: r.field }) }}</label>
            <select
              v-if="editing.editor === 'select'"
              :id="`edit-${r.field}`"
              v-model="editing.text"
              class="rounded-sm border border-border-strong bg-background px-2 py-1 font-mono"
            >
              <option value="">
                {{ t("discovery.table.empty") }}
              </option>
              <option
                v-for="(o, i) in selectOptions(r.field, r.f)"
                :key="i"
                :value="String(i)"
              >
                {{ o.label }}
              </option>
            </select>
            <textarea
              v-else-if="editing.editor === 'json'"
              :id="`edit-${r.field}`"
              v-model="editing.text"
              rows="6"
              class="w-full rounded-sm border border-border-strong bg-background p-2 font-mono text-xs"
              :aria-invalid="editing.error ? 'true' : undefined"
              :aria-describedby="editing.error ? `edit-${r.field}-error` : undefined"
            />
            <input
              v-else
              :id="`edit-${r.field}`"
              v-model="editing.text"
              :type="editing.editor === 'number' ? 'number' : 'text'"
              class="rounded-sm border border-border-strong bg-background px-2 py-1 font-mono"
              :aria-invalid="editing.error ? 'true' : undefined"
              :aria-describedby="editing.error ? `edit-${r.field}-error` : undefined"
            >
            <p
              v-if="editing.error"
              :id="`edit-${r.field}-error`"
              role="alert"
              class="mt-1 text-danger"
            >
              {{ editing.error }}
            </p>
            <div class="mt-2 flex gap-2">
              <Button
                size="sm"
                @click="apply"
              >
                {{ t("discovery.table.apply") }}
              </Button>
              <Button
                size="sm"
                variant="outline"
                @click="editing = undefined"
              >
                {{ t("discovery.table.cancel") }}
              </Button>
            </div>
          </td>
        </tr>
      </template>
    </tbody>
  </table>
</template>
