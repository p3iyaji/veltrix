<script setup lang="ts">
// Environment detail (UX S-12; E27-01, E27-03, owner decisions 2026-12-29). Four tabs edit
// one draft of `.veltrix/environments/<name>.json`, saved together like the pipeline editor:
//   - Variables & secrets (E27-02): variables in the file; secret names declared in the file
//     with their values in the vault (set through a write-only field, never shown), and values
//     still stored for names no longer declared.
//   - Status: whether the file is valid, which server its target means here and whether that
//     server is prepared; deployments come with E29.
//   - Server & domains: the target and, on this computer, the server it means (bound through
//     the native dialog, or the server with the target's name); how it's deployed; domains and
//     TLS.
//   - Processes: worker counts and the scheduler, overriding project.json.
//   - Policies: each readiness policy, at its kind's default or set here.
// The draft is checked by the engine as it changes (environment.validate). Save refuses an
// invalid file, asks natively for sensitive changes, and refuses when the file changed on disk
// (offering to save over it); then it offers a commit.
import type { EnvironmentGetResult, SecretListResult, ServerListResult } from "@veltrix/ipc-types";
import { EngineError } from "@veltrix/ipc-client";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import SecretValue from "@/components/veltrix/SecretValue.vue";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { at, copyJson, kindLabel, METHOD_LABELS, METHODS, POLICIES, setAt, valueLabel, type PolicyField } from "@/lib/environments";
import { toastError } from "@/lib/errors";

const props = defineProps<{ projectId: string; name: string }>();
const { t } = useI18n();
const { announce } = useAnnouncer("environment");

type Server = ServerListResult["servers"][number];
type Finding = EnvironmentGetResult["findings"][number];
type Doc = Record<string, unknown>;

const meta = computed(() => ({ project_id: props.projectId }));
const result = ref<EnvironmentGetResult>();
const servers = ref<Server[]>([]);
const error = ref<unknown>();
const base = ref<Doc | null>(null);
const draft = ref<Doc>({});
const findings = ref<Finding[]>([]);

const dirty = computed(() => base.value !== null && JSON.stringify(draft.value) !== JSON.stringify(base.value));
const errors = computed(() => findings.value.filter((f) => f.severity === "error"));
const warnings = computed(() => findings.value.filter((f) => f.severity !== "error"));

async function load() {
  try {
    const [r, s] = await Promise.all([
      engine.call("environment.get", { name: props.name }, meta.value),
      engine.call("server.list", {}),
    ]);
    result.value = r;
    servers.value = s.servers;
    base.value = (r.environment as Doc | null) ?? null;
    draft.value = copyJson(base.value ?? {});
    findings.value = r.findings;
    error.value = undefined;
  } catch (e) {
    error.value = e;
  }
}
watch(() => [props.projectId, props.name], () => void load(), { immediate: true });

// ---- Checking the draft ----
let timer: ReturnType<typeof setTimeout> | undefined;
async function validate() {
  try {
    const r = await engine.call("environment.validate", { name: props.name, environment: copyJson(draft.value) }, meta.value);
    findings.value = r.findings;
  } catch (e) {
    console.error("environment.validate failed", e);
  }
}
watch(draft, () => {
  if (!dirty.value) return;
  clearTimeout(timer);
  timer = setTimeout(() => void validate(), 300);
}, { deep: true });

function set(path: string[], value: unknown) {
  draft.value = setAt(draft.value, path, value);
}

// ---- Tabs ----
const TABS = ["status", "variables", "server", "processes", "policies"] as const;
type Tab = (typeof TABS)[number];
const tab = ref<Tab>("status");
const TAB_LABELS = computed<Record<Tab, string>>(() => ({
  status: t("environment.tabs.status"),
  variables: t("environment.tabs.variables"),
  server: t("environment.tabs.server"),
  processes: t("environment.tabs.processes"),
  policies: t("environment.tabs.policies"),
}));
function onTabKey(e: KeyboardEvent) {
  const i = TABS.indexOf(tab.value);
  const next = e.key === "ArrowRight" ? TABS[(i + 1) % TABS.length] : e.key === "ArrowLeft" ? TABS[(i + TABS.length - 1) % TABS.length] : undefined;
  if (!next) return;
  e.preventDefault();
  tab.value = next;
  (document.getElementById(`env-tab-${next}`) as HTMLElement | null)?.focus();
}

// ---- Variables & secrets (E27-02) ----
type Stored = SecretListResult["secrets"][number];
const stored = ref<Stored[]>([]);
async function loadSecrets() {
  try {
    stored.value = (await engine.call("secret.list", { scope: "environment", environment: props.name }, meta.value)).secrets;
  } catch {
    stored.value = [];
  }
}
watch(() => [props.projectId, props.name], () => void loadSecrets(), { immediate: true });

type Variables = Record<string, string | number | boolean>;
const variables = computed<Variables>(() => (draft.value.variables as Variables | undefined) ?? {});
const newVariable = ref("");
function setVariable(name: string, raw: string) {
  const was = variables.value[name];
  const value = typeof was === "number" && raw.trim() !== "" && !Number.isNaN(Number(raw))
    ? Number(raw)
    : typeof was === "boolean" && (raw === "true" || raw === "false")
      ? raw === "true"
      : raw;
  set(["variables", name], value);
}
function addVariable() {
  const name = newVariable.value.trim();
  if (!name) return;
  set(["variables", name], "");
  newVariable.value = "";
}
function removeVariable(name: string) {
  set(["variables", name], undefined);
}
/** The variable looks like a secret (rule E014). */
function looksSecret(name: string): boolean {
  return warnings.value.some((f) => f.rule === "E014" && f.pointer === `/variables/${name}`);
}

type Declared = { name?: string; required?: boolean; description?: string };
const declared = computed<Declared[]>(() => (Array.isArray(draft.value.secrets) ? (draft.value.secrets as Declared[]) : []));
const savedSecretNames = computed(() => {
  const list = (base.value?.secrets as Declared[] | undefined) ?? [];
  return new Set(list.map((x) => x.name).filter((n): n is string => !!n));
});
/** Values still in the vault for names the file no longer declares. */
const undeclared = computed(() => {
  const names = new Set(declared.value.map((d) => d.name));
  return stored.value.filter((x) => !names.has(x.name));
});
function storedFor(name: string | undefined): Stored | null {
  return stored.value.find((x) => x.name === name) ?? null;
}
const newSecret = ref("");
function addSecret() {
  const name = newSecret.value.trim();
  if (!name) return;
  set(["secrets"], [...declared.value, { name }]);
  newSecret.value = "";
}
function removeSecret(name: string | undefined) {
  const list = declared.value.filter((d) => d.name !== name);
  set(["secrets"], list.length ? list : undefined);
}
/** Move to secrets: declares the name and removes the variable; its value is set again. */
function moveToSecrets(name: string) {
  const list = declared.value.some((d) => d.name === name) ? declared.value : [...declared.value, { name }];
  draft.value = setAt(setAt(draft.value, ["secrets"], list), ["variables", name], undefined);
  announce(t("environment.variables.moved", { name }));
}

// ---- Server & domains ----
const kind = computed(() => String(draft.value.kind ?? ""));
const targetName = computed(() => String(draft.value.target ?? ""));
const server = computed(() => result.value?.server ?? null);
/** The target was changed in the draft: what it means here is known after saving. */
const targetChanged = computed(() => base.value !== null && targetName.value !== String(base.value.target ?? ""));
const bindTo = ref("");
const binding = ref(false);
async function bind(serverId: string | null) {
  binding.value = true;
  try {
    const r = await engine.call(
      "environment.target.bind",
      { target: targetName.value, ...(serverId ? { server_id: serverId } : {}) },
      meta.value,
    );
    announce(r.server ? t("environment.server.bound", { label: r.server.label }) : t("environment.server.unbound"));
    bindTo.value = "";
    await load();
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("environment.server.declined"));
    else toastError(e, t("environment.server.bindFailed"));
  } finally {
    binding.value = false;
  }
}

type Domain = { host: string; primary?: boolean; redirect_to_primary?: boolean };
const domains = computed<Domain[]>(() => (Array.isArray(draft.value.domains) ? (draft.value.domains as Domain[]) : []));
const newDomain = ref("");
function setDomains(list: Domain[]) {
  set(["domains"], list.length ? list : undefined);
}
function addDomain() {
  const host = newDomain.value.trim().toLowerCase();
  if (!host) return;
  setDomains([...domains.value, { host, ...(domains.value.length ? {} : { primary: true }) }]);
  newDomain.value = "";
}
function removeDomain(i: number) {
  const list = domains.value.filter((_, j) => j !== i);
  if (list.length && !list.some((d) => d.primary)) list[0] = { ...list[0]!, primary: true };
  setDomains(list);
}
function makePrimary(i: number) {
  setDomains(domains.value.map((d, j) => ({ ...d, primary: j === i })));
}

// ---- Processes ----
type Workers = Record<string, { count?: number }>;
const workers = computed<Workers>(() => (at(draft.value, ["processes", "workers"]) as Workers | undefined) ?? {});
const newWorker = ref("");
function setWorker(name: string, count: number | undefined) {
  set(["processes", "workers", name], count === undefined ? undefined : { count });
}
function addWorker() {
  const name = newWorker.value.trim();
  if (!name) return;
  setWorker(name, 1);
  newWorker.value = "";
}
const scheduler = computed(() => {
  const v = at(draft.value, ["processes", "scheduler", "enabled"]);
  return v === true ? "on" : v === false ? "off" : "default";
});
function setScheduler(v: string) {
  set(["processes", "scheduler", "enabled"], v === "on" ? true : v === "off" ? false : undefined);
}

// ---- Policies ----
function policyValue(p: PolicyField): string {
  const v = at(draft.value, ["policies", ...p.path]);
  return v === undefined ? "default" : String(v);
}
function policyDefault(p: PolicyField): unknown {
  return at(result.value?.defaults, p.key === "vulnerabilities" ? ["vulnerabilities", "block_at"] : [p.key]);
}
function setPolicy(p: PolicyField, raw: string) {
  const v = raw === "default" ? undefined : raw === "true" ? true : raw === "false" ? false : raw;
  set(["policies", ...p.path], v);
}
function warningFor(p: PolicyField): Finding | undefined {
  return warnings.value.find((f) => f.pointer === `/policies/${p.path.join("/")}`);
}

// ---- Save ----
const saving = ref(false);
const conflict = ref(false);
const written = ref<string[]>([]);
async function save(overwrite = false) {
  if (errors.value.length) {
    toast.error(t("environment.save.invalid"));
    return;
  }
  saving.value = true;
  try {
    const r = await engine.call(
      "environment.save",
      { name: props.name, environment: copyJson(draft.value), base: base.value ? copyJson(base.value) : null, overwrite },
      meta.value,
    );
    conflict.value = false;
    written.value = r.written;
    announce(r.written.length ? t("environment.save.saved") : t("environment.save.nothing"));
    await load();
  } catch (e) {
    if (e instanceof EngineError && e.code === "VALIDATION_CONFIG_DRIFT") conflict.value = true;
    else if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("environment.save.declined"));
    else toastError(e, t("environment.save.failed"));
  } finally {
    saving.value = false;
  }
}
function discard() {
  draft.value = copyJson(base.value ?? {});
  conflict.value = false;
  findings.value = result.value?.findings ?? [];
}
async function commit() {
  try {
    const r = await engine.call(
      "git.commit",
      { message: t("environment.save.commitMessage", { name: props.name }), paths: written.value as [string, ...string[]], generated: false },
      meta.value,
    );
    toast.success(r.sha ? t("environments.committed", { sha: r.sha.slice(0, 7) }) : t("environments.nothingToCommit"));
    written.value = [];
  } catch (e) {
    toastError(e, t("environments.commitFailed"));
  }
}
</script>

<template>
  <div
    class="flex flex-col gap-4"
    data-section="environment"
  >
    <RouterLink
      :to="{ name: 'project-environments', params: { projectId } }"
      class="text-sm underline-offset-2 hover:underline"
      data-action="back-to-environments"
    >
      {{ t("environment.back") }}
    </RouterLink>
    <ErrorExplanation
      v-if="error"
      :error="error"
    />
    <p
      v-else-if="result && result.state !== 'present'"
      class="text-sm"
      :data-state="result.state"
    >
      {{ result.state === "missing" ? t("environment.missing", { name }) : t("environment.unreadable", { name }) }}
    </p>

    <template v-if="result?.state === 'present'">
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <h2 class="text-lg font-semibold">
          {{ name }}
          <span class="ml-1 text-sm font-normal text-muted-foreground">{{ kindLabel(kind) }}</span>
        </h2>
      </div>

      <div
        role="tablist"
        class="flex gap-1 border-b"
        :aria-label="t('environment.tabs.label')"
        @keydown="onTabKey"
      >
        <button
          v-for="x in TABS"
          :id="`env-tab-${x}`"
          :key="x"
          type="button"
          role="tab"
          :aria-selected="tab === x"
          :aria-controls="`env-panel-${x}`"
          :tabindex="tab === x ? 0 : -1"
          class="border-b-2 px-3 py-1.5 text-sm"
          :class="tab === x ? 'border-primary font-medium' : 'border-transparent text-muted-foreground'"
          :data-tab="x"
          @click="tab = x"
        >
          {{ TAB_LABELS[x] }}
        </button>
      </div>

      <!-- Status -->
      <section
        v-if="tab === 'status'"
        id="env-panel-status"
        role="tabpanel"
        aria-labelledby="env-tab-status"
        class="flex flex-col gap-2 text-sm"
        data-panel="status"
      >
        <p data-validity>
          {{ errors.length ? t("environment.status.invalid", { count: errors.length }) : t("environment.status.valid") }}
        </p>
        <p data-status-server>
          <template v-if="targetName === 'local'">
            {{ t("environments.thisComputer") }}
          </template>
          <template v-else-if="server">
            {{ t("environments.onServer", { label: server.label, host: server.host }) }}
            <span v-if="server.ready === true"> · {{ t("environment.status.prepared") }}</span>
            <RouterLink
              v-else
              :to="{ name: 'server', params: { serverId: server.server_id } }"
              class="ml-1 underline-offset-2 hover:underline"
            >{{ server.ready === false ? t("environments.notPrepared") : t("environment.status.notInspected") }}</RouterLink>
          </template>
          <template v-else>
            {{ t("environments.noServer", { target: targetName }) }}
          </template>
        </p>
        <p class="text-muted-foreground">
          {{ t("environments.notDeployed") }}
        </p>
      </section>

      <!-- Variables & secrets -->
      <section
        v-if="tab === 'variables'"
        id="env-panel-variables"
        role="tabpanel"
        aria-labelledby="env-tab-variables"
        class="flex flex-col gap-5 text-sm"
        data-panel="variables"
      >
        <fieldset class="flex flex-col gap-2">
          <legend class="font-medium">
            {{ t("environment.variables.title") }}
          </legend>
          <p class="text-xs text-muted-foreground">
            {{ t("environment.variables.help") }}
          </p>
          <ul
            v-if="Object.keys(variables).length"
            class="flex flex-col gap-2"
          >
            <li
              v-for="(v, n) in variables"
              :key="n"
              class="flex flex-wrap items-end gap-2"
              :data-variable="n"
            >
              <label class="flex flex-col gap-1">
                <span class="font-mono text-xs">{{ n }}</span>
                <Input
                  :model-value="String(v)"
                  class="w-64"
                  @update:model-value="(x) => setVariable(String(n), String(x))"
                />
              </label>
              <Button
                v-if="looksSecret(String(n))"
                size="sm"
                variant="outline"
                data-action="move-to-secrets"
                @click="moveToSecrets(String(n))"
              >
                {{ t("environment.variables.move") }}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                :aria-label="t('environment.variables.remove', { name: n })"
                @click="removeVariable(String(n))"
              >
                {{ t("environment.domains.removeShort") }}
              </Button>
              <p
                v-if="looksSecret(String(n))"
                class="w-full text-xs text-warning"
                data-looks-secret
              >
                {{ t("environment.variables.looksSecret") }}
              </p>
            </li>
          </ul>
          <form
            class="flex items-end gap-2"
            @submit.prevent="addVariable"
          >
            <label class="flex flex-col gap-1">
              <span class="text-xs font-medium">{{ t("environment.variables.add") }}</span>
              <Input
                v-model="newVariable"
                name="variable"
                class="font-mono"
                pattern="[A-Z_][A-Z0-9_]{0,127}"
              />
            </label>
            <Button
              type="submit"
              size="sm"
              variant="outline"
              :disabled="!newVariable.trim()"
              data-action="add-variable"
            >
              {{ t("environment.domains.addButton") }}
            </Button>
          </form>
        </fieldset>

        <fieldset class="flex flex-col gap-2">
          <legend class="font-medium">
            {{ t("environment.secrets.title") }}
          </legend>
          <p class="text-xs text-muted-foreground">
            {{ t("environment.secrets.help") }}
          </p>
          <ul class="flex flex-col gap-3">
            <li
              v-for="d in declared"
              :key="d.name"
              class="flex flex-col gap-1 rounded-lg border p-3"
              :data-secret="d.name"
            >
              <div class="flex items-baseline justify-between gap-2">
                <span class="font-mono">{{ d.name }}</span>
                <Button
                  size="sm"
                  variant="ghost"
                  :aria-label="t('environment.secrets.undeclare', { name: d.name ?? '' })"
                  data-action="undeclare"
                  @click="removeSecret(d.name)"
                >
                  {{ t("environment.secrets.undeclareShort") }}
                </Button>
              </div>
              <SecretValue
                v-if="d.name"
                :project-id="projectId"
                :environment="name"
                :name="d.name"
                :stored="storedFor(d.name)"
                :unsaved="!savedSecretNames.has(d.name)"
                @changed="loadSecrets"
              />
            </li>
            <li
              v-for="x in undeclared"
              :key="`stored-${x.name}`"
              class="flex flex-col gap-1 rounded-lg border border-dashed p-3"
              :data-undeclared="x.name"
            >
              <span class="font-mono">{{ x.name }}</span>
              <p class="text-xs text-muted-foreground">
                {{ t("environment.secrets.notDeclared") }}
              </p>
              <SecretValue
                :project-id="projectId"
                :environment="name"
                :name="x.name"
                :stored="x"
                @changed="loadSecrets"
              />
            </li>
          </ul>
          <form
            class="flex items-end gap-2"
            @submit.prevent="addSecret"
          >
            <label class="flex flex-col gap-1">
              <span class="text-xs font-medium">{{ t("environment.secrets.add") }}</span>
              <Input
                v-model="newSecret"
                name="secret"
                class="font-mono"
                pattern="[A-Z_][A-Z0-9_]{0,127}"
              />
            </label>
            <Button
              type="submit"
              size="sm"
              variant="outline"
              :disabled="!newSecret.trim()"
              data-action="add-secret"
            >
              {{ t("environment.domains.addButton") }}
            </Button>
          </form>
        </fieldset>
      </section>

      <!-- Server & domains -->
      <section
        v-if="tab === 'server'"
        id="env-panel-server"
        role="tabpanel"
        aria-labelledby="env-tab-server"
        class="flex flex-col gap-4 text-sm"
        data-panel="server"
      >
        <label
          v-if="kind !== 'local'"
          class="flex flex-col gap-1"
        >
          <span class="font-medium">{{ t("environment.server.target") }}</span>
          <Input
            :model-value="targetName"
            name="target"
            pattern="[a-z][a-z0-9\-]{0,62}"
            @update:model-value="(v) => set(['target'], String(v))"
          />
          <span class="text-xs text-muted-foreground">{{ t("environment.server.targetHelp") }}</span>
        </label>
        <div
          v-if="kind !== 'local' && !targetChanged"
          class="flex flex-col gap-2 rounded-lg border p-3"
          data-binding
        >
          <p v-if="server">
            {{ server.how === "bound" ? t("environment.server.boundTo", { label: server.label, host: server.host }) : t("environment.server.byLabel", { label: server.label, host: server.host }) }}
          </p>
          <p
            v-else
            class="text-warning"
          >
            {{ t("environments.noServer", { target: targetName }) }}
            <RouterLink
              :to="{ name: 'server-new' }"
              class="ml-1 underline-offset-2 hover:underline"
            >{{ t("environment.server.addServer") }}</RouterLink>
          </p>
          <div class="flex flex-wrap items-end gap-2">
            <label class="flex flex-col gap-1">
              <span class="text-xs font-medium">{{ t("environment.server.bindTo") }}</span>
              <select
                v-model="bindTo"
                name="bind_to"
                class="h-9 rounded-md border bg-background px-2"
              >
                <option value="">
                  {{ t("environment.server.choose") }}
                </option>
                <option
                  v-for="s in servers"
                  :key="s.server_id"
                  :value="s.server_id"
                >
                  {{ s.label }} ({{ s.host }})
                </option>
              </select>
            </label>
            <Button
              size="sm"
              :disabled="!bindTo || binding"
              data-action="bind"
              @click="bind(bindTo)"
            >
              {{ t("environment.server.bind") }}
            </Button>
            <Button
              v-if="server?.how === 'bound'"
              size="sm"
              variant="outline"
              :disabled="binding"
              data-action="unbind"
              @click="bind(null)"
            >
              {{ t("environment.server.unbind") }}
            </Button>
          </div>
          <p class="text-xs text-muted-foreground">
            {{ t("environment.server.bindHelp") }}
          </p>
        </div>
        <p
          v-else-if="targetChanged"
          class="text-xs text-muted-foreground"
        >
          {{ t("environment.server.saveFirst") }}
        </p>

        <label class="flex flex-col gap-1">
          <span class="font-medium">{{ t("environment.server.method") }}</span>
          <select
            :value="at(draft, ['deploy', 'method'])"
            name="method"
            class="h-9 rounded-md border bg-background px-2"
            @change="(e) => set(['deploy', 'method'], (e.target as HTMLSelectElement).value)"
          >
            <option
              v-for="m in METHODS"
              :key="m"
              :value="m"
            >
              {{ METHOD_LABELS[m] }}
            </option>
          </select>
        </label>

        <fieldset class="flex flex-col gap-2">
          <legend class="font-medium">
            {{ t("environment.domains.title") }}
          </legend>
          <ul
            v-if="domains.length"
            class="flex flex-col gap-1"
          >
            <li
              v-for="(d, i) in domains"
              :key="d.host + i"
              class="flex flex-wrap items-center gap-2"
              :data-domain="d.host"
            >
              <span class="font-mono">{{ d.host }}</span>
              <label class="flex items-center gap-1 text-xs">
                <input
                  type="radio"
                  name="primary"
                  :checked="d.primary === true"
                  @change="makePrimary(i)"
                >
                {{ t("environment.domains.primary") }}
              </label>
              <Button
                size="sm"
                variant="ghost"
                :aria-label="t('environment.domains.remove', { host: d.host })"
                @click="removeDomain(i)"
              >
                {{ t("environment.domains.removeShort") }}
              </Button>
            </li>
          </ul>
          <p
            v-else
            class="text-xs text-muted-foreground"
          >
            {{ t("environment.domains.none") }}
          </p>
          <form
            class="flex items-end gap-2"
            @submit.prevent="addDomain"
          >
            <label class="flex flex-col gap-1">
              <span class="text-xs font-medium">{{ t("environment.domains.add") }}</span>
              <Input
                v-model="newDomain"
                name="domain"
                :placeholder="t('environment.domains.placeholder')"
              />
            </label>
            <Button
              type="submit"
              size="sm"
              variant="outline"
              :disabled="!newDomain.trim()"
              data-action="add-domain"
            >
              {{ t("environment.domains.addButton") }}
            </Button>
          </form>
        </fieldset>

        <label class="flex flex-col gap-1">
          <span class="font-medium">{{ t("environment.tls.title") }}</span>
          <select
            :value="at(draft, ['proxy', 'tls']) ?? 'acme_http01'"
            name="tls"
            class="h-9 rounded-md border bg-background px-2"
            @change="(e) => set(['proxy', 'tls'], (e.target as HTMLSelectElement).value === 'acme_http01' ? undefined : 'none')"
          >
            <option value="acme_http01">
              {{ t("environment.tls.acme") }}
            </option>
            <option value="none">
              {{ t("environment.tls.none") }}
            </option>
          </select>
        </label>
      </section>

      <!-- Processes -->
      <section
        v-if="tab === 'processes'"
        id="env-panel-processes"
        role="tabpanel"
        aria-labelledby="env-tab-processes"
        class="flex flex-col gap-3 text-sm"
        data-panel="processes"
      >
        <p class="text-xs text-muted-foreground">
          {{ t("environment.processes.help") }}
        </p>
        <ul
          v-if="Object.keys(workers).length"
          class="flex flex-col gap-2"
        >
          <li
            v-for="(w, n) in workers"
            :key="n"
            class="flex items-end gap-2"
            :data-worker="n"
          >
            <label class="flex flex-col gap-1">
              <span class="text-xs font-medium">{{ t("environment.processes.count", { name: n }) }}</span>
              <Input
                type="number"
                min="0"
                max="64"
                class="w-24"
                :model-value="w.count ?? ''"
                @update:model-value="(v) => setWorker(String(n), v === '' ? undefined : Number(v))"
              />
            </label>
            <Button
              size="sm"
              variant="ghost"
              @click="setWorker(String(n), undefined)"
            >
              {{ t("environment.processes.reset") }}
            </Button>
          </li>
        </ul>
        <form
          class="flex items-end gap-2"
          @submit.prevent="addWorker"
        >
          <label class="flex flex-col gap-1">
            <span class="text-xs font-medium">{{ t("environment.processes.worker") }}</span>
            <Input
              v-model="newWorker"
              name="worker"
            />
          </label>
          <Button
            type="submit"
            size="sm"
            variant="outline"
            :disabled="!newWorker.trim()"
          >
            {{ t("environment.processes.add") }}
          </Button>
        </form>
        <label class="flex flex-col gap-1">
          <span class="font-medium">{{ t("environment.processes.scheduler") }}</span>
          <select
            :value="scheduler"
            name="scheduler"
            class="h-9 w-48 rounded-md border bg-background px-2"
            @change="(e) => setScheduler((e.target as HTMLSelectElement).value)"
          >
            <option value="default">
              {{ t("environment.processes.asProject") }}
            </option>
            <option value="on">
              {{ t("environment.processes.on") }}
            </option>
            <option value="off">
              {{ t("environment.processes.off") }}
            </option>
          </select>
        </label>
      </section>

      <!-- Policies -->
      <section
        v-if="tab === 'policies'"
        id="env-panel-policies"
        role="tabpanel"
        aria-labelledby="env-tab-policies"
        class="flex flex-col gap-2 text-sm"
        data-panel="policies"
      >
        <p class="text-xs text-muted-foreground">
          {{ t("environment.policies.help", { kind: kindLabel(kind) }) }}
        </p>
        <div
          v-for="p in POLICIES"
          :key="p.key"
          class="flex flex-col gap-1"
          :data-policy="p.key"
        >
          <label class="flex flex-wrap items-center justify-between gap-2">
            <span>{{ p.label }}</span>
            <select
              :value="policyValue(p)"
              class="h-8 rounded-md border bg-background px-2"
              @change="(e) => setPolicy(p, (e.target as HTMLSelectElement).value)"
            >
              <option value="default">
                {{ t("environment.policies.default", { value: valueLabel(policyDefault(p)) }) }}
              </option>
              <option
                v-for="v in p.values"
                :key="String(v)"
                :value="String(v)"
              >
                {{ valueLabel(v) }}
              </option>
            </select>
          </label>
          <p
            v-if="warningFor(p)"
            class="text-xs text-warning"
          >
            {{ warningFor(p)!.message }}
          </p>
        </div>
      </section>

      <!-- Findings and Save -->
      <ul
        v-if="findings.length"
        class="flex flex-col gap-1 text-xs"
        :aria-label="t('environment.findings')"
        data-findings
      >
        <li
          v-for="f in findings"
          :key="f.rule + f.pointer"
          :class="f.severity === 'error' ? 'text-danger' : 'text-warning'"
        >
          {{ f.message }}
        </li>
      </ul>
      <div
        v-if="dirty || conflict"
        class="flex flex-wrap items-center gap-2 rounded-lg border p-3 text-sm"
        data-section="save"
      >
        <p
          v-if="conflict"
          class="w-full text-warning"
          role="alert"
        >
          {{ t("environment.save.conflict") }}
        </p>
        <Button
          size="sm"
          :disabled="saving || errors.length > 0"
          data-action="save"
          @click="save(conflict)"
        >
          {{ conflict ? t("environment.save.overwrite") : t("environment.save.button") }}
        </Button>
        <Button
          size="sm"
          variant="outline"
          data-action="discard"
          @click="discard"
        >
          {{ t("environment.save.discard") }}
        </Button>
      </div>
      <div
        v-if="written.length"
        class="flex items-center gap-2 text-sm"
        data-section="commit"
      >
        <span>{{ t("environment.save.commitOffer") }}</span>
        <Button
          size="sm"
          variant="outline"
          data-action="commit"
          @click="commit"
        >
          {{ t("environment.save.commit") }}
        </Button>
      </div>
    </template>
  </div>
</template>
