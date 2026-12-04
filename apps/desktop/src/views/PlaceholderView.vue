<script setup lang="ts">
// A destination whose screen comes in a later story. The shell (E09-04) links to every
// destination of UX §5 so navigation, the palette and deep links work from the start.
import { computed } from "vue";
import { useRoute } from "vue-router";

const route = useRoute();
const title = computed(() => String(route.meta.title ?? ""));
const purpose = computed(() => String(route.meta.purpose ?? ""));
</script>

<template>
  <div class="flex flex-col gap-2 p-10">
    <h1 class="text-xl">
      {{ title }}
    </h1>
    <p class="max-w-prose text-fg-secondary">
      {{ purpose }}
    </p>
  </div>
</template>
