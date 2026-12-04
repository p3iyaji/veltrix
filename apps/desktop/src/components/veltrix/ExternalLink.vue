<script setup lang="ts">
// A link to a web page outside VELTRIX (T-UI-4/5). The page never navigates: the core checks
// it is https:, shows the whole URL in a native dialog, then opens the default browser.
import { ExternalLink } from "@lucide/vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import { engine } from "@/ipc";

const props = defineProps<{ href: string }>();
const { t } = useI18n();

async function open() {
  try {
    await engine.openExternal(props.href);
  } catch (e) {
    toast.error(t("link.openFailed"), {
      description: e instanceof Error ? e.message : String(e),
    });
  }
}
</script>

<template>
  <a
    :href="href"
    class="inline-flex items-center gap-1 text-link underline-offset-4 hover:underline"
    @click.prevent="open"
  >
    <slot />
    <ExternalLink
      class="size-3.5 shrink-0"
      aria-hidden="true"
    />
    <span class="sr-only">{{ t("link.opensInBrowser") }}</span>
  </a>
</template>
