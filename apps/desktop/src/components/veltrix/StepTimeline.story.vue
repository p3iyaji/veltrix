<script setup lang="ts">
import type { TimelineStep } from "./status";
import StepTimeline from "./StepTimeline.vue";

const deployment: TimelineStep[] = [
  { id: "approve", label: "Approved", state: "done", time: "09:12", detail: "by you (Touch ID)" },
  { id: "lock", label: "Locked the server", state: "done", time: "09:12", detail: "nobody else can deploy here now" },
  { id: "send", label: "Sent release", state: "done", time: "09:13", detail: "184 MB" },
  { id: "migrate", label: "Updated database", state: "done", time: "09:14", detail: "1 migration applied" },
  { id: "activate", label: "Switching traffic", state: "running", time: "09:14", detail: "new version healthy", progress: 60 },
  { id: "workers", label: "Restarting workers", state: "pending" },
  { id: "health", label: "Final health check", state: "pending" },
];

const failed: TimelineStep[] = [
  { id: "install", label: "Install dependencies", state: "done", time: "10:02", detail: "composer · 41 s" },
  { id: "tests", label: "Run tests", state: "failed", time: "10:03", detail: "3 of 212 failed" },
  { id: "build", label: "Build image", state: "skipped" },
  { id: "publish", label: "Publish", state: "cancelled" },
];
</script>

<template>
  <div class="grid gap-8 lg:grid-cols-2">
    <StepTimeline
      :steps="deployment"
      label="Deployment steps"
    />
    <StepTimeline
      :steps="failed"
      label="Run steps"
    />
  </div>
</template>
