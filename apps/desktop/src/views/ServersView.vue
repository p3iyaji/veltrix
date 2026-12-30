<script setup lang="ts">
// Servers (UX S-18; E25-06, owner decisions 2026-12-23): every server with what's known so far —
// host, login user, OS and architecture from the last check, whether its host key is trusted and
// a key is stored. Environments, inspection and locks join with their stories. Each server opens
// its add flow again, to finish a step left undone or remove it.
import type { ServerListResult } from "@veltrix/ipc-types";
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { engine } from "@/ipc";
import { fullTime, timeAgo } from "@/lib/time";

type Server = ServerListResult["servers"][number];

const { t } = useI18n();
const servers = ref<Server[]>();
const failed = ref<unknown>();

onMounted(async () => {
  try {
    servers.value = (await engine.call("server.list", {})).servers;
  } catch (e) {
    failed.value = e;
  }
});

const os = (s: Server) =>
  s.os_id ? [s.os_id, s.os_version].filter(Boolean).join(" ") + (s.arch ? ` · ${s.arch}` : "") : t("servers.unknown");

/** `user@host:port` as SSH writes it (the port only when it isn't 22). */
function login(s: { login_user: string | null; host: string; port: number }): string {
  return `${s.login_user ? `${s.login_user}@` : ""}${s.host}${s.port === 22 ? "" : `:${s.port}`}`;
}
</script>

<template>
  <div class="mx-auto flex max-w-5xl flex-col gap-4">
    <div class="flex items-start justify-between gap-3">
      <div>
        <h1 class="text-xl font-semibold">
          {{ t("nav.servers.title") }}
        </h1>
        <p class="text-sm text-muted-foreground">
          {{ t("nav.servers.purpose") }}
        </p>
      </div>
      <Button
        as-child
        data-action="add-server"
      >
        <RouterLink :to="{ name: 'server-new' }">
          {{ t("servers.add") }}
        </RouterLink>
      </Button>
    </div>
    <ErrorExplanation
      v-if="failed"
      :error="failed"
    />
    <p
      v-else-if="servers && !servers.length"
      class="rounded-lg border border-dashed p-6 text-center text-sm text-muted-foreground"
      data-empty
    >
      {{ t("servers.empty") }}
    </p>
    <Table v-else-if="servers">
      <TableCaption class="sr-only">
        {{ t("servers.caption") }}
      </TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead>{{ t("servers.columns.label") }}</TableHead>
          <TableHead>{{ t("servers.columns.host") }}</TableHead>
          <TableHead>{{ t("servers.columns.os") }}</TableHead>
          <TableHead>{{ t("servers.columns.hostKey") }}</TableHead>
          <TableHead>{{ t("servers.columns.key") }}</TableHead>
          <TableHead>{{ t("servers.columns.added") }}</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        <TableRow
          v-for="s in servers"
          :key="s.server_id"
          :data-server="s.label"
        >
          <TableCell>
            <RouterLink
              :to="{ name: 'server', params: { serverId: s.server_id } }"
              class="font-medium underline-offset-2 hover:underline"
            >
              {{ s.label }}
            </RouterLink>
          </TableCell>
          <TableCell class="font-mono text-xs">
            {{ login(s) }}
          </TableCell>
          <TableCell data-os>
            {{ os(s) }}
          </TableCell>
          <TableCell data-host-key>
            {{ s.host_key ? t("servers.trusted") : t("servers.notTrusted") }}
          </TableCell>
          <TableCell data-key>
            {{ s.key ? s.key.key_type : t("servers.noKey") }}
          </TableCell>
          <TableCell>
            <time
              :datetime="s.created_at"
              :title="fullTime(new Date(s.created_at))"
            >{{ timeAgo(new Date(s.created_at)) }}</time>
          </TableCell>
        </TableRow>
      </TableBody>
    </Table>
  </div>
</template>
