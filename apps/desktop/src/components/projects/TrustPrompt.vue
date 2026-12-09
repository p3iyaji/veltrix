<script setup lang="ts">
// Trust on add (SR-03; E11-02, owner decisions 2026-12-09): a repository whose own Git
// configuration can run programs is shown with those settings, and the user decides. Trusting
// goes through repository.trust, which the core confirms in a native dialog listing the same
// settings. Not trusting, or closing this, leaves the project in place with reduced trust:
// readable, but nothing from the configuration runs, and commits and pushes are refused.
import { EngineError } from "@veltrix/ipc-client";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { toastError } from "@/lib/errors";
import { useProjectsStore, type TrustInspection } from "@/stores/projects";

const props = defineProps<{ inspection: TrustInspection | undefined }>();
const emit = defineEmits<{ done: [decision: "trust" | "decline" | undefined] }>();

const { t } = useI18n();
const projects = useProjectsStore();
const busy = ref(false);
const open = computed({
  get: () => props.inspection !== undefined,
  set: (v: boolean) => {
    if (!v && !busy.value) emit("done", undefined);
  },
});

async function decide(decision: "trust" | "decline") {
  if (!props.inspection) return;
  busy.value = true;
  try {
    await projects.decide(props.inspection, decision);
    emit("done", decision);
  } catch (e) {
    // Cancelling the native dialog keeps this open, to decide again or close.
    if (!(e instanceof EngineError && e.code === "CONFIRM_DECLINED")) toastError(e, t("projects.trust.failed"));
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent
      class="max-w-xl"
      data-trust-prompt
    >
      <DialogHeader>
        <DialogTitle>{{ t("projects.trust.title") }}</DialogTitle>
        <DialogDescription>
          {{ inspection?.changed ? t("projects.trust.changed") : t("projects.trust.description") }}
        </DialogDescription>
      </DialogHeader>
      <p class="truncate text-sm text-fg-secondary">
        {{ t("projects.trust.repository") }}
        <span class="font-mono">{{ inspection?.repository }}</span>
      </p>
      <ul
        class="flex max-h-60 flex-col gap-1 overflow-auto rounded-lg border border-border p-3 font-mono text-sm"
        :aria-label="t('projects.trust.keysLabel')"
      >
        <li
          v-for="k in inspection?.keys ?? []"
          :key="`${k.origin}:${k.key}:${k.value}`"
          class="break-all"
        >
          {{ `${k.key} = ${k.value}` }}
        </li>
      </ul>
      <p class="text-sm text-fg-secondary">
        {{ t("projects.trust.reduced") }}
      </p>
      <DialogFooter>
        <Button
          variant="outline"
          :disabled="busy"
          data-trust="decline"
          @click="decide('decline')"
        >
          {{ t("projects.trust.decline") }}
        </Button>
        <Button
          :disabled="busy"
          data-trust="trust"
          @click="decide('trust')"
        >
          {{ t("projects.trust.trust") }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
