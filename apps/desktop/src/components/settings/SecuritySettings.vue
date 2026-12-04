<script setup lang="ts">
// Security (UX S-24; E09-06): device authentication, and where the vault key lives. Turning
// device authentication on or off is settings.security.set, which is high-risk: the core
// shows a native dialog and asks the user to authenticate first, whatever the setting is now.
import type { DeviceAuthSupport } from "@veltrix/ipc-client";
import { EngineError } from "@veltrix/ipc-client";
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import { Switch } from "@/components/ui/switch";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import { engine } from "@/ipc";
import { keychainRow } from "@/lib/prerequisites";
import { useEngineStore } from "@/stores/engine";
import { useSettingsStore } from "@/stores/settings";

const settings = useSettingsStore();
const { t } = useI18n();
const engineStore = useEngineStore();
const support = ref<DeviceAuthSupport>();
const busy = ref(false);

onMounted(async () => {
  try {
    support.value = await engine.deviceAuthStatus();
  } catch {
    support.value = { supported: false, method: "none", reason: "" };
  }
});

const on = computed(() => settings.settings?.device_auth ?? true);
const keychain = computed(() => keychainRow(engineStore.details?.vault));

function method(m: DeviceAuthSupport["method"]): string {
  switch (m) {
    case "local_authentication":
      return t("settings.security.method.local_authentication");
    case "windows_hello":
      return t("settings.security.method.windows_hello");
    case "polkit":
      return t("settings.security.method.polkit");
    default:
      return "";
  }
}

async function change(next: boolean) {
  busy.value = true;
  try {
    settings.settings = (await engine.call("settings.security.set", { device_auth: next })).settings;
    toast.success(next ? t("settings.security.on") : t("settings.security.off"));
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") {
      toast(t("settings.security.unchanged"));
    } else {
      toast.error(t("settings.security.failed"), {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="flex flex-col gap-8">
    <section
      class="flex flex-col gap-3"
      aria-labelledby="device-auth"
    >
      <div class="flex items-start justify-between gap-6">
        <div class="flex flex-col gap-1">
          <h3
            id="device-auth"
            class="text-lg"
          >
            {{ t("settings.security.title") }}
          </h3>
          <p
            id="device-auth-help"
            class="text-fg-secondary"
          >
            {{
              support?.supported
                ? t("settings.security.helpWith", { method: method(support.method) })
                : t("settings.security.help")
            }}
          </p>
        </div>
        <Switch
          data-setting="device_auth"
          :model-value="on"
          :disabled="busy || !settings.settings"
          aria-labelledby="device-auth"
          aria-describedby="device-auth-help"
          @update:model-value="change"
        />
      </div>
      <p
        v-if="support && !support.supported"
        data-device-auth="unavailable"
        class="rounded-lg bg-warning-bg px-4 py-3 text-fg"
      >
        {{ t("settings.security.unavailable") }}
        <template v-if="support.method === 'polkit'">
          {{ t("settings.security.fix.polkit") }}
        </template>
        <template v-else-if="support.method === 'windows_hello'">
          {{ t("settings.security.fix.windows_hello") }}
        </template>
        <template v-else-if="support.method === 'local_authentication'">
          {{ t("settings.security.fix.local_authentication") }}
        </template>
      </p>
    </section>

    <section
      class="flex flex-col gap-3"
      aria-labelledby="vault"
    >
      <h3
        id="vault"
        class="text-lg"
      >
        {{ t("settings.security.secrets") }}
      </h3>
      <div class="flex items-center justify-between gap-4">
        <p>{{ keychain.summary }}</p>
        <StatusBadge
          v-if="keychain.status !== 'running'"
          :status="keychain.status"
        />
      </div>
      <p
        v-if="keychain.why"
        class="text-fg-secondary"
      >
        {{ keychain.why }} {{ keychain.steps?.join(" ") }}
      </p>
      <p class="text-fg-secondary">
        {{ t("settings.security.export") }}
      </p>
    </section>
  </div>
</template>
