<script setup lang="ts">
// The log viewer (UX §12.2; SR-01; E22-03, owner decisions 2026-12-20): a job's log, read with
// logs.read and followed live on its topic (log batches, and log_gap re-read from the file).
// - Virtual: fixed-height rows without wrapping (horizontal scroll), only the visible ones
//   rendered, so 100,000 lines stay smooth.
// - Safe: ANSI colour and bold become styled text spans (ansi.ts); nothing is ever HTML.
// - Summary shows VELTRIX's own lines (the system stream) and everything on stderr; Full
//   shows every line. A failed job opens in Full at its end.
// - Follows the end while it's in view; scrolling up, or Pause, stops that until Resume.
// - Search finds lines (case-insensitive) with previous and next, the current one marked.
// - Download: the core's Save dialog, then logs.export writes the masked log there.
import type { Event } from "@veltrix/ipc-types";
import { ChevronDown, ChevronUp } from "@lucide/vue";
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { useTopic } from "@/composables/useTopic";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { toastError } from "@/lib/errors";
import { parseAnsi, plainText, type Segment } from "./ansi";

interface Line {
  seq: number;
  ts: string;
  stream: "stdout" | "stderr" | "system";
  step: string | null;
  line: string;
}

const props = withDefaults(
  defineProps<{
    jobId: string;
    /** A plain name for the downloaded file (letters, digits, `-`, `_`), without `.log`. */
    fileName?: string;
    /** The job failed: open in Full, at the end. */
    failed?: boolean;
    /** Visible height, in rows. */
    rows?: number;
    /** A search to start with (E22-04: a failed test's name); it shows every line. */
    search?: string;
  }>(),
  { fileName: "veltrix-job", failed: false, rows: 24, search: "" },
);
const { t } = useI18n();
const { announce } = useAnnouncer("log");

/** Each row's height, in pixels (fixed: rows don't wrap). */
const ROW = 20;
const OVERSCAN = 20;

// ---- The lines: kept out of Vue's reactivity (100k objects), with a version to watch ----

const all: Line[] = [];
/** Indices of the summary's lines (system and stderr), kept as lines arrive. */
const summaryIdx: number[] = [];
const version = ref(0);
const truncated = ref(false);
const loading = ref(true);
let lastSeq = 0;
/** Live events that came while the file was being read. */
let held: Event[] = [];

function append(batch: Line[]) {
  for (const l of batch) {
    if (l.stream === "system" || l.stream === "stderr") summaryIdx.push(all.length);
    all.push(l);
  }
  version.value++;
}

/** Reads the log file from `from` to the end so far. */
async function readFrom(from: number) {
  let next: number | null = from;
  while (next !== null) {
    const page: { lines: Line[]; next_seq: number | null; truncated: boolean } = await engine.call("logs.read", {
      job_id: props.jobId,
      from_seq: next,
      limit: 10000,
    });
    const fresh = page.lines.filter((l) => l.seq > lastSeq);
    if (fresh.length) {
      append(fresh);
      lastSeq = fresh[fresh.length - 1]!.seq;
    }
    truncated.value ||= page.truncated;
    next = page.next_seq !== null && page.next_seq > next ? page.next_seq : null;
  }
}

function apply(e: Event) {
  if (e.type === "log") {
    if (e.seq <= lastSeq) return;
    const data = e.data as { lines: Omit<Line, "seq">[] };
    append(data.lines.map((l) => ({ ...l, seq: e.seq })));
    lastSeq = e.seq;
  } else if (e.type === "log_gap") {
    const gap = e.data as { from_seq: number };
    void readFrom(Math.min(gap.from_seq, lastSeq + 1));
  }
}

useTopic(
  () => `job/${props.jobId}`,
  (e) => {
    if (loading.value) held.push(e);
    else apply(e);
  },
);

onMounted(async () => {
  try {
    await readFrom(1);
  } catch (e) {
    toastError(e, t("log.readFailed"));
  } finally {
    loading.value = false;
    for (const e of held) apply(e);
    held = [];
    if (props.failed) mode.value = "full";
    await nextTick();
    toEnd();
    findFirst();
  }
});

// ---- Summary or full ----

const mode = ref<"summary" | "full">("summary");
/** The shown lines, as indices into `all`. */
const shown = computed<number[] | null>(() => {
  void version.value;
  return mode.value === "summary" ? summaryIdx.slice() : null;
});
const count = computed(() => {
  void version.value;
  return shown.value ? shown.value.length : all.length;
});
const lineAt = (i: number): Line => all[shown.value ? shown.value[i]! : i]!;

// ---- The window ----

const box = ref<HTMLElement>();
const scrollTop = ref(0);
const follow = ref(true);
const height = computed(() => props.rows * ROW);
const first = computed(() => Math.max(0, Math.floor(scrollTop.value / ROW) - OVERSCAN));
const last = computed(() => Math.min(count.value, Math.ceil((scrollTop.value + height.value) / ROW) + OVERSCAN));
const visible = computed(() => {
  void version.value;
  const out: { index: number; line: Line; segments: Segment[] }[] = [];
  for (let i = first.value; i < last.value; i++) {
    const line = lineAt(i);
    out.push({ index: i, line, segments: parseAnsi(line.line) });
  }
  return out;
});

function toEnd() {
  const el = box.value;
  if (!el) return;
  el.scrollTop = count.value * ROW;
  scrollTop.value = el.scrollTop;
}

function onScroll() {
  const el = box.value;
  if (!el) return;
  scrollTop.value = el.scrollTop;
  const atEnd = el.scrollTop + el.clientHeight >= count.value * ROW - ROW;
  // Scrolling away from the end pauses following; back at the end resumes it.
  if (!atEnd && follow.value && !programmatic) follow.value = false;
  else if (atEnd && !follow.value && !paused.value) follow.value = true;
  programmatic = false;
}
let programmatic = false;
/** Paused with the button (not just scrolled away). */
const paused = ref(false);

watch([version, mode], async () => {
  if (!follow.value) return;
  await nextTick();
  programmatic = true;
  toEnd();
});

function togglePause() {
  paused.value = !paused.value;
  follow.value = !paused.value;
  announce(paused.value ? t("log.pausedSaid") : t("log.resumedSaid"));
  if (follow.value) {
    programmatic = true;
    toEnd();
  }
}

// ---- Search ----

const query = ref("");
const current = ref(-1);
/** Positions (in the shown lines) of lines that match. */
const matches = computed<number[]>(() => {
  void version.value;
  const q = query.value.trim().toLowerCase();
  if (!q) return [];
  const out: number[] = [];
  for (let i = 0; i < count.value; i++) {
    if (plainText(lineAt(i).line).toLowerCase().includes(q)) out.push(i);
  }
  return out;
});
const matchSet = computed(() => new Set(matches.value));

watch(query, () => {
  current.value = matches.value.length ? 0 : -1;
  if (current.value >= 0) reveal(matches.value[0]!);
  announce(query.value.trim() ? t("log.found", { count: matches.value.length }) : "");
});

/** Goes to the first match (after loading, or when a search is given from outside). */
function findFirst() {
  if (!query.value.trim()) return;
  current.value = matches.value.length ? 0 : -1;
  if (current.value >= 0) reveal(matches.value[0]!);
}

// A search from outside looks through every line.
watch(
  () => props.search,
  async (q) => {
    if (!q) return;
    mode.value = "full";
    query.value = q;
    await nextTick();
    if (!loading.value) findFirst();
  },
  { immediate: true },
);

function reveal(i: number) {
  const el = box.value;
  if (!el) return;
  follow.value = false;
  el.scrollTop = Math.max(0, i * ROW - height.value / 2);
  scrollTop.value = el.scrollTop;
}
function step(by: 1 | -1) {
  const n = matches.value.length;
  if (!n) return;
  current.value = (current.value + by + n) % n;
  reveal(matches.value[current.value]!);
  announce(t("log.match", { n: current.value + 1, count: n }));
}

// ---- Download ----

const exporting = ref(false);
async function download() {
  exporting.value = true;
  try {
    const safe = props.fileName.replace(/[^A-Za-z0-9_-]/g, "-").slice(0, 90) || "veltrix-job";
    const r = await engine.exportLog(props.jobId, `${safe}.log`);
    if (r.exported) toast.success(t("log.exported", { count: r.lines, path: r.path }));
  } catch (e) {
    toastError(e, t("log.exportFailed"));
  } finally {
    exporting.value = false;
  }
}

function fg(s: Segment) {
  const c: string[] = [];
  if (s.fg !== undefined) c.push(`ansi-fg-${s.fg}`);
  if (s.bg !== undefined) c.push(`ansi-bg-${s.bg}`);
  if (s.bold) c.push("font-bold");
  if (s.dim) c.push("opacity-70");
  if (s.italic) c.push("italic");
  if (s.underline) c.push("underline");
  return c;
}
</script>

<template>
  <div
    class="flex flex-col gap-2"
    data-log-viewer
  >
    <div class="flex flex-wrap items-center gap-2">
      <div
        role="group"
        :aria-label="t('log.view')"
        class="flex gap-1"
      >
        <Button
          size="sm"
          :variant="mode === 'summary' ? 'default' : 'outline'"
          :aria-pressed="mode === 'summary'"
          data-action="log-summary"
          @click="mode = 'summary'"
        >
          {{ t("log.summary") }}
        </Button>
        <Button
          size="sm"
          :variant="mode === 'full' ? 'default' : 'outline'"
          :aria-pressed="mode === 'full'"
          data-action="log-full"
          @click="mode = 'full'"
        >
          {{ t("log.full") }}
        </Button>
      </div>
      <label class="flex items-center gap-1 text-sm">
        <span class="sr-only">{{ t("log.search") }}</span>
        <input
          v-model="query"
          type="search"
          :placeholder="t('log.search')"
          class="w-48 rounded border border-border bg-surface px-2 py-1 text-sm"
          data-log-search
          @keydown.enter.prevent="step($event.shiftKey ? -1 : 1)"
        >
      </label>
      <span
        v-if="query.trim()"
        class="text-xs text-fg-secondary"
        data-log-matches
      >{{ matches.length ? t("log.match", { n: current + 1, count: matches.length }) : t("log.none") }}</span>
      <Button
        size="sm"
        variant="ghost"
        :disabled="!matches.length"
        :aria-label="t('log.previous')"
        data-action="log-previous"
        @click="step(-1)"
      >
        <ChevronUp
          class="size-4"
          aria-hidden="true"
        />
      </Button>
      <Button
        size="sm"
        variant="ghost"
        :disabled="!matches.length"
        :aria-label="t('log.next')"
        data-action="log-next"
        @click="step(1)"
      >
        <ChevronDown
          class="size-4"
          aria-hidden="true"
        />
      </Button>
      <Button
        size="sm"
        variant="outline"
        class="ml-auto"
        :aria-pressed="!follow"
        data-action="log-pause"
        @click="togglePause"
      >
        {{ follow ? t("log.pause") : t("log.resume") }}
      </Button>
      <Button
        size="sm"
        variant="outline"
        :disabled="exporting"
        data-action="log-download"
        @click="download"
      >
        {{ t("log.download") }}
      </Button>
    </div>
    <p
      v-if="truncated"
      class="text-xs text-fg-secondary"
      data-log-truncated
    >
      {{ t("log.truncated") }}
    </p>
    <div
      ref="box"
      class="relative overflow-auto rounded-md border border-border bg-surface font-mono text-xs"
      :style="{ height: `${height}px` }"
      role="log"
      :aria-label="t('log.label', { count })"
      aria-live="off"
      tabindex="0"
      data-log
      @scroll="onScroll"
    >
      <p
        v-if="!loading && !count"
        class="p-2 text-fg-secondary"
        data-log-empty
      >
        {{ mode === "summary" && all.length ? t("log.summaryEmpty") : t("log.empty") }}
      </p>
      <div :style="{ height: `${count * ROW}px`, minWidth: '100%' }">
        <div
          v-for="r in visible"
          :key="r.index"
          class="absolute left-0 flex w-max min-w-full items-center gap-2 whitespace-pre px-2"
          :class="[
            r.line.stream === 'stderr' ? 'text-danger' : r.line.stream === 'system' ? 'text-fg-secondary' : '',
            matchSet.has(r.index) ? (matches[current] === r.index ? 'bg-warning-bg' : 'bg-info-bg') : '',
          ]"
          :style="{ top: `${r.index * ROW}px`, height: `${ROW}px` }"
          :data-log-line="r.index"
          :data-stream="r.line.stream"
          :data-current="matches[current] === r.index ? 'true' : undefined"
        >
          <span
            v-if="r.line.step"
            class="shrink-0 text-fg-secondary"
          >{{ `${r.line.step} ` }}</span>
          <span><span
            v-for="(s, k) in r.segments"
            :key="k"
            :class="fg(s)"
          >{{ s.text }}</span></span>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
/* The 16 ANSI colours, from the status tokens where they fit, readable in both themes. */
.ansi-fg-0, .ansi-fg-8 { color: var(--color-fg-secondary); }
.ansi-fg-1, .ansi-fg-9 { color: var(--color-danger); }
.ansi-fg-2, .ansi-fg-10 { color: var(--color-success); }
.ansi-fg-3, .ansi-fg-11 { color: var(--color-warning); }
.ansi-fg-4, .ansi-fg-12, .ansi-fg-6, .ansi-fg-14 { color: var(--color-info); }
.ansi-fg-5, .ansi-fg-13 { color: var(--color-accent); }
.ansi-fg-7, .ansi-fg-15 { color: var(--color-fg); }
.ansi-bg-1, .ansi-bg-9 { background: var(--color-danger-bg); }
.ansi-bg-2, .ansi-bg-10 { background: var(--color-success-bg); }
.ansi-bg-3, .ansi-bg-11 { background: var(--color-warning-bg); }
.ansi-bg-4, .ansi-bg-12, .ansi-bg-6, .ansi-bg-14 { background: var(--color-info-bg); }
</style>
