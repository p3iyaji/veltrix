<script setup lang="ts">
// A run's test results (UX W-5; E22-04, owner decisions 2026-12-22): totals across the run,
// then each stage's reports: JUnit counts (passed, failed, errored, skipped, assertions,
// duration) and coverage (lines, branches), the failed tests with their class and message,
// and, against the previous finished run on the same branch, the new failures, the fixed ones
// and the coverage change. "Show in log" opens the stage's log searched for the test's name.
import type { PipelineRunGetResult } from "@veltrix/ipc-types";
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";

type Tests = PipelineRunGetResult["tests"];
type Report = Tests["reports"][number];
interface Failed { name: string; class?: string | null; kind: string; message?: string | null }
interface Junit { tests: number; passed: number; failures: number; errors: number; skipped: number; assertions?: number | null; duration_ms?: number | null; failed: Failed[]; file?: string; text?: string }
interface Coverage { lines_percent?: number | null; branches_percent?: number | null; lines_covered: number; lines_total: number; file?: string; text?: string }

const props = defineProps<{ tests: Tests; stageName: (id: string) => string }>();
const emit = defineEmits<{ showInLog: [stage: string, search: string] }>();
const { t } = useI18n();

const junits = (reports: Report[]) => reports.filter((r) => r.kind === "junit");
const key = (stage: string, f: Failed) => `${stage}\u0000${f.class ?? ""}\u0000${f.name}`;

const totals = computed(() => {
  const all = junits(props.tests.reports).map((r) => r.summary as unknown as Junit);
  return {
    passed: all.reduce((n, j) => n + j.passed, 0),
    failed: all.reduce((n, j) => n + j.failures + j.errors, 0),
    skipped: all.reduce((n, j) => n + j.skipped, 0),
    reports: all.length,
  };
});

/** The stages with reports, in the order they first reported. */
const stages = computed(() => {
  const ids: string[] = [];
  for (const r of props.tests.reports) if (!ids.includes(r.stage_id)) ids.push(r.stage_id);
  return ids.map((id) => {
    const mine = props.tests.reports.filter((r) => r.stage_id === id);
    const theirs = props.tests.previous?.reports.filter((r) => r.stage_id === id) ?? [];
    const failed = junits(mine).flatMap((r) => (r.summary as unknown as Junit).failed ?? []);
    const before = junits(theirs).flatMap((r) => (r.summary as unknown as Junit).failed ?? []);
    const compared = junits(theirs).length > 0;
    const beforeKeys = new Set(before.map((f) => key(id, f)));
    const nowKeys = new Set(failed.map((f) => key(id, f)));
    return {
      id,
      junits: junits(mine).map((r) => r.summary as unknown as Junit),
      coverages: mine
        .filter((r) => r.kind === "coverage")
        .map((r) => {
          const c = r.summary as unknown as Coverage;
          const was = theirs.find((p) => p.kind === "coverage" && (p.summary as unknown as Coverage).file === c.file)?.summary as unknown as
            | Coverage
            | undefined;
          const delta =
            c.lines_percent != null && was?.lines_percent != null ? Math.round((c.lines_percent - was.lines_percent) * 10) / 10 : null;
          return { ...c, delta };
        }),
      failed: failed.map((f) => ({ ...f, isNew: compared && !beforeKeys.has(key(id, f)) })),
      fixed: compared ? before.filter((f) => !nowKeys.has(key(id, f))) : [],
    };
  });
});

function duration(ms?: number | null): string {
  if (ms == null) return "";
  const s = Math.round(ms / 1000);
  if (s < 60) return t("runs.duration.seconds", { s });
  const m = Math.floor(s / 60);
  if (m < 60) return t("runs.duration.minutes", { m, s: String(s % 60).padStart(2, "0") });
  return t("runs.duration.hours", { h: Math.floor(m / 60), m: String(m % 60).padStart(2, "0") });
}
const signed = (n: number) => (n > 0 ? `+${n}` : `${n}`);

/** A JUnit report in one line: counts, then assertions and duration when known. */
function junitText(j: Junit): string {
  let text = t("tests.junit", { passed: j.passed, failed: j.failures + j.errors, skipped: j.skipped });
  if (j.assertions != null) text += t("tests.assertions", { count: j.assertions });
  if (j.duration_ms != null) text += t("tests.took", { duration: duration(j.duration_ms) });
  return text;
}
function coverageText(c: Coverage & { delta: number | null }): string {
  return (c.text ?? "") + (c.delta !== null ? t("tests.delta", { delta: signed(c.delta) }) : "");
}
</script>

<template>
  <section
    v-if="tests.reports.length"
    class="flex flex-col gap-3"
    aria-labelledby="run-tests"
    data-section="tests"
  >
    <div class="flex flex-wrap items-baseline gap-3">
      <h2
        id="run-tests"
        class="text-md font-medium"
      >
        {{ t("tests.title") }}
      </h2>
      <p
        v-if="totals.reports"
        class="text-sm"
        data-tests-totals
      >
        {{ t("tests.totals", { passed: totals.passed, failed: totals.failed, skipped: totals.skipped }) }}
      </p>
      <p
        v-if="tests.previous"
        class="text-xs text-fg-secondary"
        data-tests-compared
      >
        {{ t("tests.compared", { number: tests.previous.number }) }}
      </p>
    </div>
    <article
      v-for="s in stages"
      :key="s.id"
      class="flex flex-col gap-2 rounded-lg border border-border p-3"
      :aria-labelledby="`tests-${s.id}`"
      :data-tests-stage="s.id"
    >
      <h3
        :id="`tests-${s.id}`"
        class="text-sm font-semibold"
      >
        {{ stageName(s.id) }}
      </h3>
      <p
        v-for="(j, i) in s.junits"
        :key="`j${i}`"
        class="text-sm"
        data-tests-junit
      >
        {{ junitText(j) }}
      </p>
      <p
        v-for="(c, i) in s.coverages"
        :key="`c${i}`"
        class="text-sm"
        data-tests-coverage
      >
        {{ coverageText(c) }}
      </p>
      <div
        v-if="s.failed.length"
        class="flex flex-col gap-1"
      >
        <h4 class="text-xs font-medium uppercase text-fg-secondary">
          {{ t("tests.failed", { count: s.failed.length }) }}
        </h4>
        <ul class="flex flex-col gap-1">
          <li
            v-for="(f, i) in s.failed"
            :key="i"
            class="flex flex-wrap items-baseline gap-2 text-sm"
            :data-failed-test="f.name"
          >
            <span class="font-mono text-danger">{{ f.class ? `${f.class} › ${f.name}` : f.name }}</span>
            <span
              v-if="f.isNew"
              class="rounded bg-danger-bg px-1 text-xs text-danger"
              data-new-failure
            >{{ t("tests.new") }}</span>
            <span
              v-if="f.kind === 'error'"
              class="text-xs text-fg-secondary"
            >{{ t("tests.errored") }}</span>
            <span
              v-if="f.message"
              class="basis-full text-fg-secondary"
            >{{ f.message }}</span>
            <Button
              size="sm"
              variant="ghost"
              :aria-label="t('tests.showInLogOf', { name: f.name })"
              data-action="show-in-log"
              @click="emit('showInLog', s.id, f.name)"
            >
              {{ t("tests.showInLog") }}
            </Button>
          </li>
        </ul>
      </div>
      <div
        v-if="s.fixed.length"
        class="flex flex-col gap-1"
        data-tests-fixed
      >
        <h4 class="text-xs font-medium uppercase text-fg-secondary">
          {{ t("tests.fixed", { count: s.fixed.length }) }}
        </h4>
        <ul class="flex flex-col gap-1 text-sm">
          <li
            v-for="(f, i) in s.fixed"
            :key="i"
            class="font-mono text-success"
            :data-fixed-test="f.name"
          >
            {{ f.class ? `${f.class} › ${f.name}` : f.name }}
          </li>
        </ul>
      </div>
    </article>
  </section>
</template>
