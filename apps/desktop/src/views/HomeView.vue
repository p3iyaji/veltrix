<script setup lang="ts">
// Placeholder home. The home screen is E09-09; the app shell around it is E09-04.
import { storeToRefs } from "pinia";
import EngineStatusLine from "../components/EngineStatus.vue";
import { useEngineStore } from "../stores/engine";

const tagline = "Build. Test. Ship.";
const { status } = storeToRefs(useEngineStore());
</script>

<template>
  <main>
    <h1>VELTRIX</h1>
    <p>{{ tagline }}</p>
    <EngineStatusLine :status="status" />
  </main>
</template>
