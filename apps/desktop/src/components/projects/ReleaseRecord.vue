<script setup lang="ts">
// One release's record (FR-10; E28-01, owner decisions 2026-12-29): what was recorded when the
// pipeline built it (commit, digest, platform, catalogue, dependency versions, images, SBOM,
// smoke test, author, time), the run that built it with its test results, and the previous
// build from the same branch with the commits since. The deployment parts of FR-10
// (environment, readiness, diff, migrations, backup, logs) are listed as coming with
// deployments. Download SBOM goes through the core's system Save dialog. "Send to a server"
// (E28-02) starts a release.transfer job for an environment whose target is a server here;
// its progress and log are on the job's page.
import type { EnvironmentListResult, ReleaseGetResult, ReleaseTransferResult } from "@veltrix/ipc-types";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import { engine } from "@/ipc";
import { toastError } from "@/lib/errors";
import { smokeStatus } from "@/lib/releases";
import { fullTime } from "@/lib/time";

const props = defineProps<{ projectId: string; rid: string }>();
const { t } = useI18n();

type Release = ReleaseGetResult["release"];
const release = ref<Release>();
const error = ref<unknown>();
const meta = computed(() => ({ project_id: props.projectId }));

async function load() {
  try {
    release.value = (await engine.call("release.get", { rid: props.rid }, meta.value)).release;
    error.value = undefined;
  } catch (e) {
    error.value = e;
  }
}
watch(() => [props.projectId, props.rid], () => void load(), { immediate: true });

type Dep = { kind: string; name: string; version: string | null };
type Commit = { sha: string; subject: string; author: string };
type Report = { stage_id: string; kind: string; summary: Record<string, number | null> | null };
const deps = computed(() => (release.value?.dependencies ?? []) as Dep[]);
const commits = computed(() => (release.value?.commits_since_previous ?? []) as Commit[]);
const tests = computed(() => (release.value?.tests ?? []) as Report[]);
const previous = computed(() => release.value?.previous as { rid: string; commit_sha: string } | null | undefined);
const smokeLabel = computed(() =>
  release.value?.smoke_test === "passed"
    ? t("release.smoke.passed")
    : release.value?.smoke_test === "failed"
      ? t("release.smoke.failed")
      : t("release.smoke.notRun"),
);
const images = computed(() => (Array.isArray(release.value?.resolved_images) ? (release.value!.resolved_images as Record<string, unknown>[]) : []));

const exporting = ref(false);
async function downloadSbom() {
  exporting.value = true;
  try {
    const r = await engine.exportSbom(props.projectId, props.rid);
    if (r.exported) toast.success(t("release.sbom.saved", { path: r.path }));
  } catch (e) {
    toastError(e, t("release.sbom.failed"));
  } finally {
    exporting.value = false;
  }
}

type Env = EnvironmentListResult["environments"][number];
const targets = ref<Env[]>([]);
const chosen = ref("");
const sending = ref(false);
const sent = ref<ReleaseTransferResult>();
const sendError = ref<unknown>();
async function loadTargets() {
  try {
    const r = await engine.call("environment.list", {}, meta.value);
    targets.value = r.environments.filter((e) => e.server && !e.local);
    if (!targets.value.some((e) => e.name === chosen.value)) chosen.value = targets.value[0]?.name ?? "";
  } catch {
    targets.value = [];
  }
}
watch(() => props.projectId, () => void loadTargets(), { immediate: true });
async function send() {
  if (!chosen.value) return;
  sending.value = true;
  sendError.value = undefined;
  sent.value = undefined;
  try {
    sent.value = await engine.call("release.transfer", { rid: props.rid, environment: chosen.value }, meta.value);
  } catch (e) {
    sendError.value = e;
  } finally {
    sending.value = false;
  }
}

/** A JUnit report's summary in words. */
function junit(s: Record<string, number | null> | null): string {
  if (!s) return "";
  return t("release.tests.junit", { passed: s.passed ?? 0, failed: (s.failed ?? 0) + (s.errored ?? 0), skipped: s.skipped ?? 0 });
}
function coverage(s: Record<string, number | null> | null): string {
  if (!s || s.lines === null || s.lines === undefined) return "";
  return t("release.tests.coverage", { lines: Number(s.lines).toFixed(1) });
}
</script>

<template>
  <div
    class="flex flex-col gap-5 text-sm"
    data-section="release"
  >
    <RouterLink
      :to="{ name: 'project-releases', params: { projectId } }"
      class="underline-offset-2 hover:underline"
      data-action="back-to-releases"
    >
      {{ t("release.back") }}
    </RouterLink>
    <ErrorExplanation
      v-if="error"
      :error="error"
    />
    <template v-if="release">
      <div class="flex flex-wrap items-start justify-between gap-2">
        <div>
          <h2 class="font-mono text-lg font-semibold">
            {{ release.rid }}
          </h2>
          <p v-if="release.subject">
            {{ release.subject }}
          </p>
        </div>
        <StatusBadge
          :status="smokeStatus(release.smoke_test)"
          :label="smokeLabel"
        />
      </div>

      <dl
        class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1"
        data-record
      >
        <dt class="text-muted-foreground">
          {{ t("release.fields.commit") }}
        </dt>
        <dd class="font-mono text-xs">
          {{ release.commit_sha }}
        </dd>
        <dt class="text-muted-foreground">
          {{ t("release.fields.digest") }}
        </dt>
        <dd
          class="break-all font-mono text-xs"
          data-digest
        >
          {{ release.digest }}
          <span class="text-muted-foreground">({{ release.digest_kind === "image_id" ? t("release.fields.imageId") : t("release.fields.archive") }})</span>
        </dd>
        <dt class="text-muted-foreground">
          {{ t("release.fields.platform") }}
        </dt>
        <dd>{{ release.platform }}</dd>
        <dt class="text-muted-foreground">
          {{ t("release.fields.built") }}
        </dt>
        <dd>
          <RouterLink
            :to="{ name: 'project-run', params: { projectId, number: release.run_number } }"
            class="underline-offset-2 hover:underline"
          >
            {{ t("release.fields.run", { number: release.run_number }) }}
          </RouterLink>
          · {{ release.branch ?? t("releases.noBranch") }} · {{ fullTime(new Date(release.created_at)) }}
        </dd>
        <dt class="text-muted-foreground">
          {{ t("release.fields.author") }}
        </dt>
        <dd>{{ release.author }}</dd>
        <dt class="text-muted-foreground">
          {{ t("release.fields.catalogue") }}
        </dt>
        <dd>{{ release.catalogue_version }}</dd>
        <dt class="text-muted-foreground">
          {{ t("release.fields.config") }}
        </dt>
        <dd class="font-mono text-xs">
          {{ release.config_hash.slice(0, 16) }}
        </dd>
      </dl>

      <section
        class="flex flex-col gap-1"
        aria-labelledby="release-deps"
        data-section="dependencies"
      >
        <h3
          id="release-deps"
          class="font-semibold"
        >
          {{ t("release.dependencies") }}
        </h3>
        <ul v-if="deps.length">
          <li
            v-for="d in deps"
            :key="d.kind + d.name"
            :data-dependency="d.name"
          >
            {{ d.name }} {{ d.version ?? "" }}
          </li>
        </ul>
        <p
          v-else
          class="text-muted-foreground"
        >
          {{ t("release.noDependencies") }}
        </p>
        <p
          v-if="images.length"
          class="text-xs text-muted-foreground"
        >
          {{ t("release.images", { count: images.length }) }}
        </p>
      </section>

      <section
        class="flex flex-col gap-1"
        aria-labelledby="release-tests"
        data-section="tests"
      >
        <h3
          id="release-tests"
          class="font-semibold"
        >
          {{ t("release.tests.title") }}
        </h3>
        <ul v-if="tests.length">
          <li
            v-for="(r, i) in tests"
            :key="r.stage_id + i"
          >
            <span class="font-mono text-xs">{{ r.stage_id }}</span>:
            {{ r.kind === "coverage" ? coverage(r.summary) : junit(r.summary) }}
          </li>
        </ul>
        <p
          v-else
          class="text-muted-foreground"
        >
          {{ t("release.tests.none") }}
        </p>
      </section>

      <section
        class="flex flex-col gap-1"
        aria-labelledby="release-previous"
        data-section="previous"
      >
        <h3
          id="release-previous"
          class="font-semibold"
        >
          {{ t("release.previous.title") }}
        </h3>
        <template v-if="previous">
          <p>
            <RouterLink
              :to="{ name: 'project-release', params: { projectId, rid: previous.rid } }"
              class="font-mono underline-offset-2 hover:underline"
            >
              {{ previous.rid }}
            </RouterLink>
          </p>
          <ul
            v-if="commits.length"
            class="text-xs"
            data-commits
          >
            <li
              v-for="c in commits"
              :key="c.sha"
            >
              <span class="font-mono">{{ c.sha.slice(0, 7) }}</span> {{ c.subject }}
            </li>
          </ul>
        </template>
        <p
          v-else
          class="text-muted-foreground"
        >
          {{ t("release.previous.none") }}
        </p>
      </section>

      <section
        class="flex flex-col gap-1"
        aria-labelledby="release-sbom"
        data-section="sbom"
      >
        <h3
          id="release-sbom"
          class="font-semibold"
        >
          {{ t("release.sbom.title") }}
        </h3>
        <Button
          v-if="release.sbom"
          size="sm"
          variant="outline"
          class="self-start"
          :disabled="exporting"
          data-action="download-sbom"
          @click="downloadSbom"
        >
          {{ t("release.sbom.download") }}
        </Button>
        <p
          v-else
          class="text-muted-foreground"
        >
          {{ t("release.sbom.none") }}
        </p>
      </section>

      <section
        v-if="release.digest_kind === 'image_id'"
        class="flex flex-col gap-2"
        aria-labelledby="release-transfer"
        data-section="transfer"
      >
        <h3
          id="release-transfer"
          class="font-semibold"
        >
          {{ t("release.transfer.title") }}
        </h3>
        <p class="text-muted-foreground">
          {{ t("release.transfer.explain") }}
        </p>
        <div
          v-if="targets.length"
          class="flex flex-wrap items-center gap-2"
        >
          <label
            for="release-transfer-env"
            class="text-muted-foreground"
          >{{ t("release.transfer.environment") }}</label>
          <select
            id="release-transfer-env"
            v-model="chosen"
            class="rounded-md border bg-background px-2 py-1"
            data-field="transfer-environment"
          >
            <option
              v-for="e in targets"
              :key="e.name"
              :value="e.name"
            >
              {{ t("release.transfer.option", { name: e.name, server: e.server?.label ?? "" }) }}
            </option>
          </select>
          <Button
            size="sm"
            :disabled="sending || !chosen"
            data-action="send-release"
            @click="send"
          >
            {{ t("release.transfer.send") }}
          </Button>
        </div>
        <p
          v-else
          class="text-muted-foreground"
          data-transfer-none
        >
          {{ t("release.transfer.none") }}
        </p>
        <p
          v-if="sent"
          role="status"
          data-transfer-started
        >
          {{ t("release.transfer.started", { server: sent.server.label, folder: sent.app_root }) }}
          <RouterLink
            :to="{ name: 'job', params: { id: sent.job_id } }"
            class="underline-offset-2 hover:underline"
          >
            {{ t("release.transfer.follow") }}
          </RouterLink>
        </p>
        <ErrorExplanation
          v-if="sendError"
          :error="sendError"
        />
      </section>

      <section
        class="flex flex-col gap-1"
        aria-labelledby="release-deployments"
        data-section="deployments"
      >
        <h3
          id="release-deployments"
          class="font-semibold"
        >
          {{ t("release.deployments.title") }}
        </h3>
        <p class="text-muted-foreground">
          {{ t("release.deployments.none") }}
        </p>
      </section>
    </template>
  </div>
</template>
