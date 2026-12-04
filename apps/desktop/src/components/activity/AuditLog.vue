<script setup lang="ts">
// The audit log (UX S-23, Engine Spec §14; E09-11): newest first, filtered by action, time
// and correlation ID in the engine (audit.list), with chain verification (audit.verify) and
// export to a file the user picks in the system Save dialog (the core's export_audit).
import type { AuditRecord, AuditVerifyResult } from "@veltrix/ipc-types";
import { Download, ShieldCheck } from "@lucide/vue";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { engine } from "@/ipc";
import { toastError } from "@/lib/errors";
import { fullTime, timeAgo } from "@/lib/time";

const { t } = useI18n();
const PAGE = 100;
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

const action = ref("");
const fromDay = ref("");
const toDay = ref("");
const correlation = ref("");

/** A local day (YYYY-MM-DD from a date input) as the UTC time it starts at. */
function startOf(day: string, plusDays = 0): string | undefined {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  if (!m) return undefined;
  return new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]) + plusDays).toISOString();
}

const correlationInvalid = computed(() => correlation.value.trim() !== "" && !UUID.test(correlation.value.trim()));
const filters = computed(() => {
  const f: Record<string, string> = {};
  if (action.value.trim()) f.action = action.value.trim();
  const from = startOf(fromDay.value);
  const to = startOf(toDay.value, 1);
  if (from) f.from = from;
  if (to) f.to = to;
  if (correlation.value.trim() && !correlationInvalid.value) f.correlation_id = correlation.value.trim();
  return f;
});
const filtered = computed(() => Object.keys(filters.value).length > 0);

const records = ref<AuditRecord[]>([]);
const next = ref<number | null>(null);
const loading = ref(false);
const error = ref<unknown>();

async function load(more = false) {
  loading.value = true;
  error.value = undefined;
  try {
    const r = await engine.call("audit.list", {
      order: "desc",
      ...filters.value,
      ...(more && next.value ? { before_seq: next.value } : {}),
      limit: PAGE,
    });
    records.value = more ? [...records.value, ...r.records] : r.records;
    next.value = r.records.length === PAGE ? r.next_before_seq : null;
  } catch (e) {
    error.value = e;
  } finally {
    loading.value = false;
  }
}
void load();

function clear() {
  action.value = "";
  fromDay.value = "";
  toDay.value = "";
  correlation.value = "";
  void load();
}

const verifying = ref(false);
const verification = ref<AuditVerifyResult>();
async function verify() {
  verifying.value = true;
  try {
    verification.value = await engine.call("audit.verify", {});
  } catch (e) {
    toastError(e, t("activity.audit.verifyFailed"));
  } finally {
    verifying.value = false;
  }
}
const brokenReason = computed(() => {
  switch (verification.value?.first_broken?.reason) {
    case "records_missing":
      return t("activity.audit.broken.records_missing");
    case "prev_hash_mismatch":
      return t("activity.audit.broken.prev_hash_mismatch");
    case "record_altered":
      return t("activity.audit.broken.record_altered");
    default:
      return "";
  }
});

const exporting = ref(false);
async function exportLog() {
  exporting.value = true;
  try {
    const day = new Date().toISOString().slice(0, 10);
    const r = await engine.exportAudit(`veltrix-audit-${day}.jsonl`);
    if (r.exported) toast.success(t("activity.audit.exported", { count: r.records, path: r.path }));
    // The export is itself audited: show it.
    if (r.exported) await load();
  } catch (e) {
    toastError(e, t("activity.audit.exportFailed"));
  } finally {
    exporting.value = false;
  }
}

/** The record's details as one line; never secret values (Engine Spec §14). */
const details = (r: AuditRecord) => (Object.keys(r.data).length ? JSON.stringify(r.data) : "");
</script>

<template>
  <div class="flex flex-col gap-4">
    <div class="flex flex-wrap items-center gap-3">
      <Button
        variant="outline"
        :disabled="verifying"
        data-activity="verify"
        @click="verify"
      >
        <ShieldCheck
          class="size-4"
          aria-hidden="true"
        />
        {{ verifying ? t("activity.audit.verifying") : t("activity.audit.verify") }}
      </Button>
      <Button
        variant="outline"
        :disabled="exporting"
        data-activity="export"
        @click="exportLog"
      >
        <Download
          class="size-4"
          aria-hidden="true"
        />
        {{ t("activity.audit.export") }}
      </Button>
    </div>

    <div
      v-if="verification"
      role="status"
      data-activity="verification"
      :data-ok="verification.ok"
      :class="verification.ok ? 'bg-success-bg' : 'bg-danger-bg'"
      class="flex flex-col gap-1 rounded-lg px-4 py-3"
    >
      <p
        :class="verification.ok ? 'text-success' : 'text-danger'"
        class="font-semibold"
      >
        {{ verification.ok ? t("activity.audit.intact") : t("activity.audit.changed") }}
      </p>
      <p v-if="verification.ok">
        {{ t("activity.audit.checked", { count: verification.checked }) }}
        <template v-if="verification.from_checkpoint !== null">
          {{ t("activity.audit.fromCheckpoint", { seq: verification.from_checkpoint }) }}
        </template>
      </p>
      <p v-else-if="verification.first_broken">
        {{ t("activity.audit.brokenAt", { seq: verification.first_broken.seq, reason: brokenReason }) }}
        {{ t("activity.audit.lastGood", { seq: verification.last_good_seq }) }}
      </p>
    </div>

    <form
      class="flex flex-wrap items-end gap-3"
      :aria-label="t('activity.audit.filters')"
      @submit.prevent="load()"
    >
      <label class="flex flex-col gap-1 text-sm">
        <span class="text-fg-secondary">{{ t("activity.audit.action") }}</span>
        <Input
          v-model="action"
          class="w-56"
          :placeholder="t('activity.audit.actionPlaceholder')"
          data-filter="action"
        />
      </label>
      <label class="flex flex-col gap-1 text-sm">
        <span class="text-fg-secondary">{{ t("activity.audit.from") }}</span>
        <Input
          v-model="fromDay"
          type="date"
          class="w-40"
          data-filter="from"
        />
      </label>
      <label class="flex flex-col gap-1 text-sm">
        <span class="text-fg-secondary">{{ t("activity.audit.to") }}</span>
        <Input
          v-model="toDay"
          type="date"
          class="w-40"
          data-filter="to"
        />
      </label>
      <label class="flex flex-col gap-1 text-sm">
        <span class="text-fg-secondary">{{ t("activity.audit.correlation") }}</span>
        <Input
          v-model="correlation"
          class="w-80 font-mono"
          :aria-invalid="correlationInvalid || undefined"
          aria-describedby="correlation-help"
          data-filter="correlation"
        />
      </label>
      <Button
        type="submit"
        :disabled="loading || correlationInvalid"
      >
        {{ t("activity.audit.apply") }}
      </Button>
      <Button
        v-if="filtered"
        type="button"
        variant="ghost"
        @click="clear"
      >
        {{ t("activity.audit.clear") }}
      </Button>
    </form>
    <p
      id="correlation-help"
      :class="correlationInvalid ? 'text-danger' : 'text-fg-secondary'"
      class="-mt-2 text-sm"
    >
      {{ correlationInvalid ? t("activity.audit.correlationInvalid") : t("activity.audit.correlationHelp") }}
    </p>

    <ErrorExplanation
      v-if="error"
      :error="error"
      :context="t('activity.audit.loadFailed')"
    />

    <Table v-if="records.length">
      <TableHeader>
        <TableRow>
          <TableHead>{{ t("activity.audit.when") }}</TableHead>
          <TableHead>{{ t("activity.audit.action") }}</TableHead>
          <TableHead>{{ t("activity.audit.actor") }}</TableHead>
          <TableHead>{{ t("activity.audit.details") }}</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        <TableRow
          v-for="r in records"
          :key="r.seq"
          :data-seq="r.seq"
        >
          <TableCell>
            <time
              :datetime="r.ts"
              :title="fullTime(new Date(r.ts))"
            >{{ timeAgo(new Date(r.ts)) }}</time>
          </TableCell>
          <TableCell class="font-mono text-sm">
            {{ r.action }}
          </TableCell>
          <TableCell class="font-mono text-sm">
            {{ r.actor }}
          </TableCell>
          <TableCell class="max-w-md truncate font-mono text-sm whitespace-nowrap">
            <span :title="details(r)">{{ details(r) }}</span>
          </TableCell>
        </TableRow>
      </TableBody>
    </Table>
    <p
      v-else-if="!loading && !error"
      class="text-fg-secondary"
    >
      {{ filtered ? t("activity.audit.emptyFiltered") : t("activity.audit.empty") }}
    </p>

    <div v-if="next">
      <Button
        variant="outline"
        :disabled="loading"
        @click="load(true)"
      >
        {{ t("activity.loadMore") }}
      </Button>
    </div>
  </div>
</template>
