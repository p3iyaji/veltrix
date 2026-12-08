import { useLocalStorage } from "@vueuse/core";
import { defineStore } from "pinia";
import { ref } from "vue";

/** What the shell has open (UX §4): the palette, the jobs drawer, notifications, workspaces. */
export const useShellStore = defineStore("shell", () => {
  const paletteOpen = ref(false);
  const jobsOpen = ref(false);
  const notificationsOpen = ref(false);
  /** The Manage workspaces dialog (E11-01). */
  const workspacesOpen = ref(false);
  /** The sidebar shows icons only; remembered on this computer. */
  const sidebarCollapsed = useLocalStorage("veltrix.sidebar.collapsed", false);
  return { paletteOpen, jobsOpen, notificationsOpen, workspacesOpen, sidebarCollapsed };
});
