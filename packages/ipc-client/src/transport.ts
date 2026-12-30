/** How the client reaches the Tauri core: its commands and events. */
export interface Transport {
  /** Runs a core command; rejects with what the command returned as its error. */
  invoke<T>(command: string, args: Record<string, unknown>): Promise<T>;
  /** Listens for a core event; resolves to a function that stops listening. */
  listen<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
}

/** The core's commands and events (apps/desktop/src-tauri). */
export const COMMANDS = {
  call: "engine_call",
  subscribe: "events_subscribe",
  unsubscribe: "events_unsubscribe",
  openExternal: "open_external",
  restart: "engine_restart",
  deviceAuth: "device_auth_status",
  exportAudit: "export_audit",
  exportLog: "export_log",
  exportSbom: "export_sbom",
  importServerKey: "import_server_key",
  pickFolder: "pick_folder",
  updateCheck: "update_check",
  updateInstall: "update_install",
} as const;

export const EVENTS = {
  event: "engine-event",
  resumed: "engine-events-resumed",
  updateProgress: "update-progress",
} as const;
