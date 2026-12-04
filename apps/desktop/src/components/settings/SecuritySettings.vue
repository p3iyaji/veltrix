<script setup lang="ts">
// Security (UX S-24; E09-06): device authentication, and where the vault key lives. Turning
// device authentication on or off is settings.security.set, which is high-risk: the core
// shows a native dialog and asks the user to authenticate first, whatever the setting is now.
import type { DeviceAuthSupport } from "@veltrix/ipc-client";
import { EngineError } from "@veltrix/ipc-client";
import { computed, onMounted, ref } from "vue";
import { toast } from "vue-sonner";
import { Switch } from "@/components/ui/switch";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import { engine } from "@/ipc";
import { keychainRow } from "@/lib/prerequisites";
import { useEngineStore } from "@/stores/engine";
import { useSettingsStore } from "@/stores/settings";

const settings = useSettingsStore();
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

const METHOD = {
  local_authentication: "Touch ID or your Mac's password",
  windows_hello: "Windows Hello",
  polkit: "your computer password",
  none: "",
} as const;

async function change(next: boolean) {
  busy.value = true;
  try {
    settings.settings = (await engine.call("settings.security.set", { device_auth: next })).settings;
    toast.success(next ? "Device authentication is on" : "Device authentication is off");
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") {
      toast("Device authentication wasn't changed");
    } else {
      toast.error("Device authentication couldn't be changed", {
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
            Device authentication
          </h3>
          <p
            id="device-auth-help"
            class="text-fg-secondary"
          >
            Before risky actions, such as deploying to production or exporting secrets, VELTRIX asks you
            to prove it's you<template v-if="support?.supported">
              with {{ METHOD[support.method] }}
            </template>, so nobody can do them from your unlocked computer.
            Turning this on or off asks you to authenticate first.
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
        This computer can't do device authentication, so risky actions only ask you to confirm.
        <template v-if="support.method === 'polkit'">
          Install VELTRIX from its .deb or .rpm package to use your computer password.
        </template>
        <template v-else-if="support.method === 'windows_hello'">
          Set up Windows Hello in Settings › Accounts › Sign-in options.
        </template>
        <template v-else-if="support.method === 'local_authentication'">
          Set a password for your Mac user in System Settings › Users & Groups.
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
        Secrets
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
        Exporting your secrets to an encrypted file, to move them to another computer, isn't available yet.
      </p>
    </section>
  </div>
</template>
