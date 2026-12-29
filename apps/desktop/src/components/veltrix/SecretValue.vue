<script setup lang="ts">
// One secret's value (UX SecretField; E27-02, owner decisions 2026-12-29): whether it's set
// (version, when it changed), never the value. Set value / Replace opens a write-only field
// (paste or type, never shown again): the value goes once to secret.set and the field is
// cleared at once, whether it worked or not. Generate (E27-06) has the engine make a strong
// random value and store it, so it never reaches the page. Delete value asks inline. For production and
// staging environments the engine also asks in the native dialog; declining changes nothing.
import { EngineError } from "@veltrix/ipc-client";
import { computed, nextTick, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import ConfirmBar from "@/components/veltrix/ConfirmBar.vue";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { toastError } from "@/lib/errors";
import { fullTime } from "@/lib/time";

const props = defineProps<{
  projectId: string;
  /** null for the pipeline's secrets. */
  environment: string | null;
  name: string;
  /** What the vault holds (names only), or null when there's no value. */
  stored: { version: number; updated_at: string } | null;
  /** The name is only in the unsaved draft: its value can be set once the file is saved. */
  unsaved?: boolean;
}>();
const emit = defineEmits<{ changed: [] }>();
const { t } = useI18n();
const { announce } = useAnnouncer("secret");

const editing = ref(false);
const deleting = ref(false);
const busy = ref(false);
const value = ref("");
const scope = computed(() =>
  props.environment ? { scope: "environment" as const, environment: props.environment } : { scope: "pipeline" as const },
);
const id = computed(() => `secret-${props.environment ?? "pipeline"}-${props.name}`);

async function open() {
  editing.value = true;
  await nextTick();
  (document.getElementById(id.value) as HTMLInputElement | null)?.focus();
}

async function save() {
  const v = value.value;
  value.value = "";
  if (!v) return;
  busy.value = true;
  try {
    await engine.call("secret.set", { ...scope.value, name: props.name, value: v }, { project_id: props.projectId });
    editing.value = false;
    announce(props.stored ? t("secrets.replaced", { name: props.name }) : t("secrets.saved", { name: props.name }));
    emit("changed");
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("secrets.declined"));
    else toastError(e, t("secrets.failed"));
  } finally {
    busy.value = false;
  }
}

async function generate() {
  busy.value = true;
  try {
    await engine.call("secret.set", { ...scope.value, name: props.name, generate: true }, { project_id: props.projectId });
    editing.value = false;
    value.value = "";
    announce(t("secrets.generated", { name: props.name }));
    emit("changed");
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("secrets.declined"));
    else toastError(e, t("secrets.failed"));
  } finally {
    busy.value = false;
  }
}

async function remove() {
  busy.value = true;
  try {
    await engine.call("secret.delete", { ...scope.value, name: props.name }, { project_id: props.projectId });
    deleting.value = false;
    announce(t("secrets.deleted", { name: props.name }));
    emit("changed");
  } catch (e) {
    deleting.value = false;
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("secrets.declined"));
    else toastError(e, t("secrets.deleteFailed"));
  } finally {
    busy.value = false;
  }
}

/** When it last changed, if the time can be read. */
function when(at: string): string | undefined {
  const d = new Date(at);
  return Number.isNaN(d.getTime()) ? undefined : fullTime(d);
}

function cancel() {
  value.value = "";
  editing.value = false;
}
</script>

<template>
  <div
    class="flex flex-col gap-2"
    :data-secret-state="unsaved ? 'unsaved' : stored ? 'set' : 'missing'"
  >
    <p
      class="text-sm"
      data-secret-value
    >
      <template v-if="unsaved">
        {{ t("secrets.unsaved") }}
      </template>
      <template v-else-if="stored">
        {{ when(stored.updated_at) ? t("secrets.isSet", { version: stored.version, when: when(stored.updated_at) }) : t("secrets.isSetNoTime", { version: stored.version }) }}
      </template>
      <span
        v-else
        class="text-warning"
      >{{ t("secrets.notSet") }}</span>
    </p>
    <form
      v-if="editing"
      class="flex flex-wrap items-end gap-2"
      autocomplete="off"
      @submit.prevent="save"
    >
      <label
        class="flex flex-col gap-1 text-sm"
        :for="id"
      >
        <span class="font-medium">{{ t("secrets.newValue", { name }) }}</span>
        <Input
          :id="id"
          v-model="value"
          type="password"
          autocomplete="new-password"
          spellcheck="false"
          name="secret_value"
        />
        <span class="text-xs text-muted-foreground">{{ t("secrets.writeOnly") }}</span>
      </label>
      <Button
        type="submit"
        size="sm"
        :disabled="busy || !value"
        data-action="save-secret"
      >
        {{ t("secrets.save") }}
      </Button>
      <Button
        type="button"
        size="sm"
        variant="outline"
        data-action="cancel-secret"
        @click="cancel"
      >
        {{ t("confirm.cancel") }}
      </Button>
    </form>
    <div
      v-else-if="!unsaved && !deleting"
      class="flex flex-wrap gap-2"
    >
      <Button
        size="sm"
        variant="outline"
        :disabled="busy"
        data-action="set-secret"
        @click="open"
      >
        {{ stored ? t("secrets.replace") : t("secrets.set") }}
      </Button>
      <Button
        size="sm"
        variant="outline"
        :disabled="busy"
        data-action="generate-secret"
        @click="generate"
      >
        {{ stored ? t("secrets.regenerate") : t("secrets.generate") }}
      </Button>
      <Button
        v-if="stored"
        size="sm"
        variant="ghost"
        :disabled="busy"
        data-action="delete-secret"
        @click="deleting = true"
      >
        {{ t("secrets.delete") }}
      </Button>
    </div>
    <ConfirmBar
      v-if="deleting"
      :message="t('secrets.deleteConfirm', { name })"
      :confirm-label="t('secrets.delete')"
      tone="danger"
      :busy="busy"
      @confirm="remove"
      @cancel="deleting = false"
    />
  </div>
</template>
