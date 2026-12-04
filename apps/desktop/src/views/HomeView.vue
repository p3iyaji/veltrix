<script setup lang="ts">
// Placeholder home. The home screen (attention list, running jobs, recent deployments, next
// actions) is E09-09.
import { storeToRefs } from "pinia";
import EngineStatusLine from "../components/EngineStatus.vue";
import { useEngineStore } from "../stores/engine";

const { status } = storeToRefs(useEngineStore());
</script>

<template>
  <div class="flex flex-col gap-3 p-10">
    <h1 class="text-xl">
      Home
    </h1>
    <p class="font-heading text-lg text-fg-secondary">
      Build. Test. Ship.
    </p>
    <EngineStatusLine :status="status" />
  </div>
</template>
