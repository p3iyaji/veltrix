<script setup lang="ts">
// The prerequisite checks (UX S-01): one row each for Git, the container runtime and the
// keychain, with what to do when one fails. The runtime's install options and fixes come
// from runtime.guide (E08-07): free and open-source first, with licence notes.
import { LoaderCircle, RefreshCw } from "@lucide/vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import ExternalLink from "@/components/veltrix/ExternalLink.vue";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import { useSetupStore } from "@/stores/setup";

const setup = useSetupStore();
const { t } = useI18n();

function licence(l: "open_source" | "free_personal" | "paid_for_larger_organisations") {
  switch (l) {
    case "open_source":
      return t("checks.licence.open_source");
    case "free_personal":
      return t("checks.licence.free_personal");
    case "paid_for_larger_organisations":
      return t("checks.licence.paid_for_larger_organisations");
  }
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <ul
      class="flex flex-col divide-y divide-border rounded-lg border border-border bg-raised"
      :aria-label="t('checks.listLabel')"
    >
      <li
        v-for="row in setup.rows"
        :key="row.id"
        :data-check="row.id"
        class="flex flex-col gap-3 px-5 py-4"
      >
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="flex min-w-0 flex-col">
            <h2 class="font-semibold">
              {{ row.title }}
            </h2>
            <p class="text-fg-secondary">
              {{ row.summary }}
            </p>
          </div>
          <span
            v-if="row.status === 'running'"
            class="inline-flex items-center gap-1.5 text-sm text-fg-secondary"
          >
            <LoaderCircle
              class="size-4 animate-spin"
              aria-hidden="true"
            />
            {{ t("checks.checking") }}
          </span>
          <StatusBadge
            v-else
            :status="row.status"
          />
        </div>

        <div
          v-if="row.why || row.steps"
          class="flex flex-col gap-2"
        >
          <p v-if="row.why">
            {{ row.why }}
          </p>
          <ol
            v-if="row.steps"
            class="flex list-decimal flex-col gap-1 pl-5"
          >
            <li
              v-for="step in row.steps"
              :key="step"
            >
              {{ step }}
            </li>
          </ol>
        </div>

        <template v-if="row.id === 'runtime' && setup.guide && row.status === 'failed'">
          <p
            v-if="setup.guide.licence_note"
            class="text-fg-secondary"
          >
            {{ setup.guide.licence_note }}
          </p>
          <ul
            v-if="setup.guide.options.length && (setup.guide.state === 'missing' || setup.guide.state === 'too_old')"
            class="flex flex-col gap-3"
            :aria-label="t('checks.runtimesLabel')"
          >
            <li
              v-for="option in setup.guide.options"
              :key="option.id"
              class="flex flex-col gap-1 rounded-md bg-sunken px-4 py-3"
            >
              <div class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
                <span class="font-semibold">{{ option.name }}</span>
                <span class="text-sm text-fg-secondary">{{ licence(option.licence) }}</span>
              </div>
              <p class="text-fg-secondary">
                {{ option.licence_note }}
              </p>
              <p>{{ option.install }}</p>
              <ExternalLink :href="option.url">
                {{ t("checks.get", { name: option.name }) }}
              </ExternalLink>
            </li>
          </ul>
          <div
            v-for="fix in setup.guide.fixes"
            :key="fix.capability"
            class="flex flex-col gap-1 rounded-md bg-sunken px-4 py-3"
          >
            <span class="font-semibold">{{ fix.title }}</span>
            <p class="text-fg-secondary">
              {{ fix.detail }}
            </p>
            <ol class="flex list-decimal flex-col gap-1 pl-5">
              <li
                v-for="step in fix.steps"
                :key="step"
              >
                {{ step }}
              </li>
            </ol>
          </div>
        </template>
      </li>
    </ul>

    <ErrorExplanation
      v-if="setup.error"
      :error="setup.error"
      :context="t('checks.failed')"
    />

    <div>
      <Button
        variant="outline"
        :disabled="setup.checking"
        @click="setup.check(true)"
      >
        <RefreshCw
          class="size-4"
          aria-hidden="true"
        />
        {{ t("common.checkAgain") }}
      </Button>
    </div>
  </div>
</template>
