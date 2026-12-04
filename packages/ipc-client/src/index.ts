// The engine IPC as the desktop page reaches it: through the Tauri core, which forwards calls,
// answers confirmations in native dialogs, and keeps the event connection (Engine Spec §4.7,
// §4.11; E04-09, E09-01). Transport-agnostic: the app passes Tauri's invoke and listen.
export * from "./transport";
export * from "./client";
export * from "./events";
