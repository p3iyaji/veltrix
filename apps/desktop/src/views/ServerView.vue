<script setup lang="ts">
// Add a server (UX S-19, flow F-6; E25-06, owner decisions 2026-12-23). New: host, port, the
// user VELTRIX logs in as and an optional expected fingerprint. Then, for a server that exists,
// each step shows what's done and what's left:
//   1. Key: generate one (default) or import a file (the core's Open dialog: the page never
//      holds the private key). The public key can be copied into the provider's panel.
//   2. Host key: Connect shows the key the server presents; Trust… goes through the core's
//      native dialog. An expected fingerprint that matches is trusted without a prompt.
//   3. Install the key with a one-time password (a masked field, cleared at once), or skip it
//      when the key was added in the provider's panel.
//   4. Check connection: a key login records the OS and architecture.
// Once they're done, they fold away under "Connection" and the server detail (S-20, E26-06)
// follows: inspection, preparing the server with change plans, and host key history.
// Remove keeps the server for history (refused while a project's target uses it).
import type { ServerHostkeyProbeResult, ServerListResult } from "@veltrix/ipc-types";
import { EngineError } from "@veltrix/ipc-client";
import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRoute, useRouter } from "vue-router";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import ConfirmBar from "@/components/veltrix/ConfirmBar.vue";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import ServerDetail from "@/components/servers/ServerDetail.vue";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { toastError } from "@/lib/errors";

type Server = ServerListResult["servers"][number];

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const { announce } = useAnnouncer("server");

const serverId = computed(() => (typeof route.params.serverId === "string" ? route.params.serverId : undefined));
const server = ref<Server>();
const failed = ref<unknown>();
const busy = ref(false);
/** The add-server steps are done: the detail takes over. */
const connected = computed(() => !!(server.value?.key && server.value.host_key && server.value.os_id));

async function load() {
  if (!serverId.value) return;
  try {
    const all = (await engine.call("server.list", {})).servers;
    server.value = all.find((s) => s.server_id === serverId.value);
    failed.value = server.value ? undefined : new Error(t("servers.notFound"));
  } catch (e) {
    failed.value = e;
  }
}
onMounted(load);
watch(serverId, load);

// ---- New server ----
const form = ref({ label: "", host: "", port: "22", login_user: "root", expected_fingerprint: "" });
async function add() {
  busy.value = true;
  try {
    const f = form.value;
    const s = await engine.call("server.add", {
      label: f.label.trim(),
      host: f.host.trim(),
      port: Number(f.port) || 22,
      login_user: f.login_user.trim(),
      ...(f.expected_fingerprint.trim() ? { expected_fingerprint: f.expected_fingerprint.trim() } : {}),
    });
    announce(t("servers.added", { label: s.label }));
    await router.replace({ name: "server", params: { serverId: s.server_id } });
  } catch (e) {
    toastError(e, t("servers.addFailed"));
  } finally {
    busy.value = false;
  }
}

// ---- 1. Key ----
const passphrase = ref("");
const needsPassphrase = ref(false);
async function generateKey() {
  busy.value = true;
  try {
    await engine.call("server.key.generate", { server_id: serverId.value ?? "" });
    announce(t("servers.key.generated"));
    await load();
  } catch (e) {
    toastError(e, t("servers.key.failed"));
  } finally {
    busy.value = false;
  }
}
async function importKey() {
  busy.value = true;
  try {
    const r = await engine.importServerKey(serverId.value ?? "", passphrase.value || undefined);
    passphrase.value = "";
    if (!r.imported) return;
    needsPassphrase.value = false;
    announce(t("servers.key.imported"));
    await load();
  } catch (e) {
    passphrase.value = "";
    if (e instanceof EngineError && e.code === "SSH_KEY_PASSPHRASE") {
      needsPassphrase.value = true;
      announce(t("servers.key.passphraseNeeded"));
    } else toastError(e, t("servers.key.failed"));
  } finally {
    busy.value = false;
  }
}
async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    toast.success(t("common.copied"));
  } catch {
    toast.error(t("settings.diagnostics.copyFailed"));
  }
}

// ---- 2. Host key ----
const probe = ref<ServerHostkeyProbeResult>();
const probeError = ref<unknown>();
async function connect() {
  busy.value = true;
  probeError.value = undefined;
  try {
    probe.value = await engine.call("server.hostkey.probe", { server_id: serverId.value ?? "" });
    if (probe.value.state === "pinned_from_expected") announce(t("servers.hostKey.fromExpected"));
    await load();
  } catch (e) {
    probeError.value = e;
  } finally {
    busy.value = false;
  }
}
async function trust() {
  if (!probe.value) return;
  busy.value = true;
  try {
    await engine.call("server.hostkey.trust", { server_id: serverId.value ?? "", fingerprint: probe.value.presented.fingerprint });
    announce(t("servers.hostKey.trusted"));
    probe.value = undefined;
    await load();
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("servers.hostKey.declined"));
    else toastError(e, t("servers.hostKey.failed"));
  } finally {
    busy.value = false;
  }
}

// ---- 3. Install ----
const password = ref("");
const installed = ref<string>();
async function install() {
  const pw = password.value;
  password.value = "";
  busy.value = true;
  try {
    const r = await engine.call("server.key.install", { server_id: serverId.value ?? "", password: pw });
    installed.value = r.already_present ? t("servers.install.present") : t("servers.install.done");
    announce(installed.value);
  } catch (e) {
    toastError(e, t("servers.install.failed"));
  } finally {
    busy.value = false;
  }
}

// ---- 4. Check ----
const checkError = ref<unknown>();
async function check() {
  busy.value = true;
  checkError.value = undefined;
  try {
    const r = await engine.call("server.check", { server_id: serverId.value ?? "" });
    server.value = r.server;
    announce(t("servers.check.done", { os: r.os_name ?? r.os_id ?? "", arch: r.arch ?? r.machine }));
  } catch (e) {
    checkError.value = e;
  } finally {
    busy.value = false;
  }
}

// ---- Remove ----
const removing = ref(false);
async function remove() {
  busy.value = true;
  try {
    await engine.call("server.remove", { server_id: serverId.value ?? "" });
    announce(t("servers.removed"));
    await router.replace({ name: "servers" });
  } catch (e) {
    removing.value = false;
    toastError(e, t("servers.removeFailed"));
  } finally {
    busy.value = false;
  }
}


/** `user@host:port` as SSH writes it (the port only when it isn't 22). */
function login(s: { login_user: string | null; host: string; port: number }): string {
  return `${s.login_user ? `${s.login_user}@` : ""}${s.host}${s.port === 22 ? "" : `:${s.port}`}`;
}
</script>

<template>
  <div class="mx-auto flex max-w-3xl flex-col gap-5">
    <RouterLink
      :to="{ name: 'servers' }"
      class="text-sm underline-offset-2 hover:underline"
      data-action="back-to-servers"
    >
      {{ t("servers.back") }}
    </RouterLink>

    <!-- New server -->
    <form
      v-if="!serverId"
      class="flex flex-col gap-4"
      data-section="new-server"
      @submit.prevent="add"
    >
      <h1 class="text-xl font-semibold">
        {{ t("servers.new.title") }}
      </h1>
      <p class="text-sm text-muted-foreground">
        {{ t("servers.new.intro") }}
      </p>
      <div class="grid gap-4 sm:grid-cols-2">
        <label class="flex flex-col gap-1 text-sm">
          <span class="font-medium">{{ t("servers.new.label") }}</span>
          <Input
            v-model="form.label"
            name="label"
            :placeholder="t('servers.new.labelPlaceholder')"
            required
          />
          <span class="text-xs text-muted-foreground">{{ t("servers.new.labelHelp") }}</span>
        </label>
        <label class="flex flex-col gap-1 text-sm">
          <span class="font-medium">{{ t("servers.new.host") }}</span>
          <Input
            v-model="form.host"
            name="host"
            :placeholder="t('servers.new.hostPlaceholder')"
            required
          />
        </label>
        <label class="flex flex-col gap-1 text-sm">
          <span class="font-medium">{{ t("servers.new.port") }}</span>
          <Input
            v-model="form.port"
            name="port"
            type="number"
            min="1"
            max="65535"
          />
        </label>
        <label class="flex flex-col gap-1 text-sm">
          <span class="font-medium">{{ t("servers.new.user") }}</span>
          <Input
            v-model="form.login_user"
            name="login_user"
            required
          />
          <span class="text-xs text-muted-foreground">{{ t("servers.new.userHelp") }}</span>
        </label>
      </div>
      <label class="flex flex-col gap-1 text-sm">
        <span class="font-medium">{{ t("servers.new.expected") }}</span>
        <Input
          v-model="form.expected_fingerprint"
          name="expected_fingerprint"
          class="font-mono"
          :placeholder="t('servers.new.expectedPlaceholder')"
        />
        <span class="text-xs text-muted-foreground">{{ t("servers.new.expectedHelp") }}</span>
      </label>
      <Button
        type="submit"
        class="self-start"
        :disabled="busy"
        data-action="save-server"
      >
        {{ t("servers.new.save") }}
      </Button>
    </form>

    <ErrorExplanation
      v-else-if="failed"
      :error="failed"
    />

    <template v-else-if="server">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 class="text-xl font-semibold">
            {{ server.label }}
          </h1>
          <p class="font-mono text-xs text-muted-foreground">
            {{ login(server) }}
          </p>
        </div>
        <Button
          v-if="!removing"
          variant="outline"
          size="sm"
          data-action="remove-server"
          @click="removing = true"
        >
          {{ t("servers.remove") }}
        </Button>
      </div>
      <ConfirmBar
        v-if="removing"
        :message="t('servers.removeConfirm', { label: server.label })"
        :confirm-label="t('servers.remove')"
        tone="danger"
        :busy="busy"
        @confirm="remove"
        @cancel="removing = false"
      />

      <details
        :open="!connected"
        class="flex flex-col gap-3"
        data-section="connection"
      >
        <summary class="cursor-pointer text-sm font-semibold">
          {{ connected ? t("servers.detail.connection") : t("servers.detail.setup") }}
        </summary>
        <ol class="mt-3 flex flex-col gap-4">
          <!-- 1. Key -->
          <li
            class="flex flex-col gap-2 rounded-lg border p-3"
            data-step="key"
            :data-done="server.key ? 'true' : 'false'"
          >
            <h2 class="text-sm font-semibold">
              {{ t("servers.key.title") }}
            </h2>
            <template v-if="server.key">
              <p class="text-sm">
                {{ t("servers.key.stored", { type: server.key.key_type }) }}
              </p>
              <pre
                class="overflow-x-auto rounded bg-muted p-2 font-mono text-xs"
                data-public-key
              >{{ server.key.public_key }}</pre>
              <Button
                variant="outline"
                size="sm"
                class="self-start"
                data-action="copy-public-key"
                @click="copy(server.key.public_key ?? '')"
              >
                {{ t("servers.key.copy") }}
              </Button>
              <p class="text-xs text-muted-foreground">
                {{ t("servers.key.copyHelp") }}
              </p>
            </template>
            <template v-else>
              <p class="text-sm text-muted-foreground">
                {{ t("servers.key.help") }}
              </p>
              <div class="flex flex-wrap items-end gap-2">
                <Button
                  size="sm"
                  :disabled="busy"
                  data-action="generate-key"
                  @click="generateKey"
                >
                  {{ t("servers.key.generate") }}
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  :disabled="busy"
                  data-action="import-key"
                  @click="importKey"
                >
                  {{ t("servers.key.import") }}
                </Button>
              </div>
              <label
                v-if="needsPassphrase"
                class="flex flex-col gap-1 text-sm"
              >
                <span class="font-medium">{{ t("servers.key.passphrase") }}</span>
                <Input
                  v-model="passphrase"
                  type="password"
                  autocomplete="off"
                  name="passphrase"
                />
                <span class="text-xs text-muted-foreground">{{ t("servers.key.passphraseHelp") }}</span>
              </label>
            </template>
          </li>

          <!-- 2. Host key -->
          <li
            class="flex flex-col gap-2 rounded-lg border p-3"
            data-step="host-key"
            :data-done="server.host_key ? 'true' : 'false'"
          >
            <h2 class="text-sm font-semibold">
              {{ t("servers.hostKey.title") }}
            </h2>
            <p
              v-if="server.host_key && !probe"
              class="text-sm"
            >
              {{ t("servers.hostKey.pinned", { type: server.host_key.key_type }) }}
              <span class="block font-mono text-xs">{{ server.host_key.fingerprint }}</span>
            </p>
            <p
              v-else-if="!probe"
              class="text-sm text-muted-foreground"
            >
              {{ t("servers.hostKey.help") }}
            </p>
            <div
              v-if="probe && (probe.state === 'unknown' || probe.state === 'changed')"
              class="flex flex-col gap-2"
              data-presented
            >
              <p
                v-if="probe.state === 'changed'"
                class="text-sm text-danger"
                role="alert"
              >
                {{ t("servers.hostKey.changed") }}
              </p>
              <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs">
                <dt class="text-muted-foreground">
                  {{ t("servers.hostKey.type") }}
                </dt>
                <dd>{{ probe.presented.key_type }}</dd>
                <dt class="text-muted-foreground">
                  {{ t("servers.hostKey.fingerprint") }}
                </dt>
                <dd class="font-mono">
                  {{ probe.presented.fingerprint }}
                </dd>
                <dt class="text-muted-foreground">
                  {{ t("servers.hostKey.algorithm") }}
                </dt>
                <dd>{{ probe.presented.host_key_algorithm }}</dd>
              </dl>
              <p
                v-if="probe.shared_with.length"
                class="text-xs text-danger"
              >
                {{ t("servers.hostKey.shared", { servers: probe.shared_with.map((s) => s.label).join(", ") }) }}
              </p>
              <Button
                size="sm"
                class="self-start"
                :disabled="busy"
                data-action="trust"
                @click="trust"
              >
                {{ t("servers.hostKey.trust") }}
              </Button>
            </div>
            <ErrorExplanation
              v-if="probeError"
              :error="probeError"
            />
            <Button
              v-if="!probe || probe.state === 'pinned' || probe.state === 'pinned_from_expected'"
              variant="outline"
              size="sm"
              class="self-start"
              :disabled="busy"
              data-action="connect"
              @click="connect"
            >
              {{ server.host_key ? t("servers.hostKey.recheck") : t("servers.hostKey.connect") }}
            </Button>
          </li>

          <!-- 3. Install -->
          <li
            v-if="server.key && server.host_key"
            class="flex flex-col gap-2 rounded-lg border p-3"
            data-step="install"
          >
            <h2 class="text-sm font-semibold">
              {{ t("servers.install.title") }}
            </h2>
            <p class="text-sm text-muted-foreground">
              {{ t("servers.install.help", { user: server.login_user ?? "" }) }}
            </p>
            <form
              class="flex flex-wrap items-end gap-2"
              @submit.prevent="install"
            >
              <label class="flex flex-col gap-1 text-sm">
                <span class="font-medium">{{ t("servers.install.password", { user: server.login_user ?? "" }) }}</span>
                <Input
                  v-model="password"
                  type="password"
                  autocomplete="off"
                  name="password"
                />
              </label>
              <Button
                type="submit"
                size="sm"
                :disabled="busy || !password"
                data-action="install"
              >
                {{ t("servers.install.button") }}
              </Button>
            </form>
            <p
              v-if="installed"
              class="text-sm text-success"
              data-installed
            >
              {{ installed }}
            </p>
            <p class="text-xs text-muted-foreground">
              {{ t("servers.install.skip") }}
            </p>
          </li>

          <!-- 4. Check -->
          <li
            v-if="server.key && server.host_key"
            class="flex flex-col gap-2 rounded-lg border p-3"
            data-step="check"
            :data-done="server.os_id ? 'true' : 'false'"
          >
            <h2 class="text-sm font-semibold">
              {{ t("servers.check.title") }}
            </h2>
            <p
              v-if="server.os_id"
              class="text-sm"
              data-checked
            >
              {{ t("servers.check.result", { os: [server.os_id, server.os_version].filter(Boolean).join(" "), arch: server.arch ?? t("servers.unknown") }) }}
            </p>
            <ErrorExplanation
              v-if="checkError"
              :error="checkError"
            />
            <Button
              size="sm"
              class="self-start"
              :disabled="busy"
              data-action="check"
              @click="check"
            >
              {{ t("servers.check.button") }}
            </Button>
            <p class="text-xs text-muted-foreground">
              {{ t("servers.check.next") }}
            </p>
          </li>
        </ol>
      </details>
      <ServerDetail
        v-if="connected && serverId"
        :server-id="serverId"
        :label="server.label"
      />
    </template>
  </div>
</template>
