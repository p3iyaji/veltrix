// The Settings sections (UX §5 sitemap, S-24; E09-06), in order.
export const SETTINGS_SECTIONS = [
  { id: "general", title: "General" },
  { id: "mode", title: "Mode" },
  { id: "runtime", title: "Container runtime" },
  { id: "git", title: "Git" },
  { id: "security", title: "Security" },
  { id: "updates", title: "Updates & catalogue" },
  { id: "privacy", title: "Privacy" },
  { id: "notifications", title: "Notifications" },
  { id: "diagnostics", title: "Diagnostics" },
  { id: "about", title: "About" },
] as const;

export type SettingsSection = (typeof SETTINGS_SECTIONS)[number]["id"];

export function sectionOf(param: unknown): SettingsSection {
  return SETTINGS_SECTIONS.find((s) => s.id === param)?.id ?? "general";
}

/** The job limits (Engine Spec §6.2) as Settings shows them. */
export const LIMITS = [
  {
    key: "limit_container_steps",
    label: "Container steps at once",
    help: "Across all projects. Automatic is half your computer's processors, so it stays usable.",
    min: 1,
    max: 64,
    automatic: true,
  },
  { key: "limit_pipeline_runs", label: "Pipeline runs at once, per project", help: "Others wait their turn.", min: 1, max: 4 },
  { key: "limit_ssh_per_server", label: "SSH connections at once, per server", help: "More can trip a server's connection limits.", min: 1, max: 8 },
  { key: "limit_git_network", label: "Git network operations at once", help: "Fetch, pull, push and clone.", min: 1, max: 16 },
  { key: "limit_discovery", label: "Project discoveries at once", help: "Reading a project to work out how it's built.", min: 1, max: 8 },
] as const;
