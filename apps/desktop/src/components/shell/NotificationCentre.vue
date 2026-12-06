<script setup lang="ts">
// The notification centre (UX §4): finished, failed and interrupted jobs and restart recovery.
// Opening it marks everything read when it closes; interrupted jobs can be resumed or
// cancelled here (Engine Spec §8.3).
import { Bell, CircleCheck, CircleX, Info, TriangleAlert, X } from "@lucide/vue";
import { storeToRefs } from "pinia";
import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import { Button } from "@/components/ui/button";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { fullTime, timeAgo } from "@/lib/time";
import { useNotificationsStore, type Notice } from "@/stores/notifications";
import { useShellStore } from "@/stores/shell";

const store = useNotificationsStore();
const { t } = useI18n();
const { notices, unread } = storeToRefs(store);
const { notificationsOpen: open } = storeToRefs(useShellStore());

const looks = {
  success: { icon: CircleCheck, class: "text-success" },
  danger: { icon: CircleX, class: "text-danger" },
  warning: { icon: TriangleAlert, class: "text-warning" },
  info: { icon: Info, class: "text-info" },
} as const;

watch(open, (now, before) => {
  if (before && !now) store.markAllRead();
});

const busy = ref<string>();
const errors = ref<Record<string, unknown>>({});
async function act(n: Notice, what: "resume" | "cancel") {
  if (!n.jobId) return;
  busy.value = n.id;
  delete errors.value[n.id];
  try {
    await (what === "resume" ? store.resume(n.jobId) : store.cancel(n.jobId));
  } catch (e) {
    errors.value[n.id] = e;
  } finally {
    busy.value = undefined;
  }
}
</script>

<template>
  <Popover v-model:open="open">
    <PopoverTrigger as-child>
      <button
        type="button"
        data-shell="notifications"
        :aria-label="t('notifications.buttonLabel', { count: unread })"
        class="relative inline-flex size-8 items-center justify-center rounded-md border bg-raised text-fg-secondary hover:text-fg"
      >
        <Bell
          class="size-4"
          aria-hidden="true"
        />
        <span
          v-if="unread"
          aria-hidden="true"
          class="absolute -top-1.5 -right-1.5 flex h-4.5 min-w-4.5 items-center justify-center rounded-full bg-primary px-1 text-xs font-semibold text-primary-foreground"
        >{{ unread }}</span>
      </button>
    </PopoverTrigger>
    <PopoverContent
      align="end"
      class="flex w-96 flex-col gap-0 p-0"
    >
      <div class="flex items-center justify-between border-b px-4 py-3">
        <h2 class="text-md">
          {{ t("notifications.title") }}
        </h2>
        <Button
          v-if="unread"
          variant="link"
          size="sm"
          class="h-auto p-0"
          @click="store.markAllRead()"
        >
          {{ t("notifications.markAllRead") }}
        </Button>
      </div>
      <ul
        v-if="notices.length"
        :aria-label="t('notifications.title')"
        class="flex max-h-[28rem] flex-col overflow-y-auto"
      >
        <li
          v-for="n in notices"
          :key="n.id"
          :data-unread="!n.read || undefined"
          :class="{ 'bg-selected/40': !n.read }"
          class="flex gap-3 border-b px-4 py-3 last:border-b-0"
        >
          <component
            :is="looks[n.tone].icon"
            :class="looks[n.tone].class"
            class="mt-0.5 size-4 shrink-0"
            aria-hidden="true"
          />
          <div class="flex min-w-0 flex-1 flex-col gap-1">
            <p class="font-medium">
              <span
                v-if="!n.read"
                class="sr-only"
              >{{ t("notifications.unread") }}</span>{{ n.title }}
            </p>
            <p
              v-if="n.body"
              class="text-sm text-fg-secondary"
            >
              {{ n.body }}
            </p>
            <time
              class="text-xs text-fg-secondary"
              :datetime="n.at.toISOString()"
              :title="fullTime(n.at)"
            >{{ timeAgo(n.at) }}</time>
            <div
              v-if="n.jobId"
              class="flex flex-wrap gap-2 pt-1"
            >
              <template v-if="n.interrupted">
                <Button
                  size="xs"
                  :disabled="busy === n.id"
                  @click="act(n, 'resume')"
                >
                  {{ t("common.resume") }}
                </Button>
                <Button
                  size="xs"
                  variant="secondary"
                  :disabled="busy === n.id"
                  @click="act(n, 'cancel')"
                >
                  {{ t("common.cancelJob") }}
                </Button>
              </template>
              <Button
                as-child
                size="xs"
                variant="ghost"
              >
                <RouterLink
                  :to="`/activity/jobs/${n.jobId}`"
                  @click="open = false"
                >
                  {{ t("common.open") }}
                </RouterLink>
              </Button>
            </div>
            <div
              v-else-if="n.to"
              class="flex flex-wrap gap-2 pt-1"
            >
              <Button
                as-child
                size="xs"
                variant="ghost"
              >
                <RouterLink
                  :to="n.to"
                  @click="open = false"
                >
                  {{ t("common.open") }}
                </RouterLink>
              </Button>
            </div>
            <ErrorExplanation
              v-if="errors[n.id]"
              :error="errors[n.id]"
              compact
            />
          </div>
          <button
            v-if="!n.interrupted"
            type="button"
            :aria-label="t('common.dismiss', { title: n.title })"
            class="size-6 shrink-0 rounded-sm text-fg-secondary hover:bg-selected hover:text-fg"
            @click="store.dismiss(n.id)"
          >
            <X
              class="m-auto size-3.5"
              aria-hidden="true"
            />
          </button>
        </li>
      </ul>
      <p
        v-else
        class="px-4 py-6 text-center text-fg-secondary"
      >
        {{ t("notifications.empty") }}
      </p>
    </PopoverContent>
  </Popover>
</template>
