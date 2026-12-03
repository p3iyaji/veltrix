// The engine IPC for the page, through the Tauri core (@veltrix/ipc-client; E09-01).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createClient, type Transport } from "@veltrix/ipc-client";

/** The core's commands and events, as the client reaches them. */
export const tauriTransport: Transport = {
  invoke: (command, args) => invoke(command, args),
  listen: (event, handler) => listen(event, (e) => handler(e.payload as never)),
};

/** Typed engine calls and event subscriptions for the whole page. */
export const engine = createClient(tauriTransport);
