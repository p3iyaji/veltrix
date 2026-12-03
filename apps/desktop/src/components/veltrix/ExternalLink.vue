<script setup lang="ts">
// A link to a web page outside VELTRIX (T-UI-4/5). The page never navigates: the core checks
// it is https:, shows the whole URL in a native dialog, then opens the default browser.
import { ExternalLink } from "@lucide/vue";
import { toast } from "vue-sonner";
import { engine } from "@/ipc";

const props = defineProps<{ href: string }>();

async function open() {
  try {
    await engine.openExternal(props.href);
  } catch (e) {
    toast.error("The link couldn't be opened", {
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
    <span class="sr-only">(opens in your browser)</span>
  </a>
</template>
