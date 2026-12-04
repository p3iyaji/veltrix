import { t } from "@/i18n";

// The Settings sections (UX §5 sitemap, S-24; E09-06), in order. Titles come from the
// messages when shown (E09-08).
export const SETTINGS_SECTIONS = [
  { id: "general", get title() { return t("settings.sections.general"); } },
  { id: "mode", get title() { return t("settings.sections.mode"); } },
  { id: "runtime", get title() { return t("settings.sections.runtime"); } },
  { id: "git", get title() { return t("settings.sections.git"); } },
  { id: "security", get title() { return t("settings.sections.security"); } },
  { id: "updates", get title() { return t("settings.sections.updates"); } },
  { id: "privacy", get title() { return t("settings.sections.privacy"); } },
  { id: "notifications", get title() { return t("settings.sections.notifications"); } },
  { id: "diagnostics", get title() { return t("settings.sections.diagnostics"); } },
  { id: "about", get title() { return t("settings.sections.about"); } },
] as const;

export type SettingsSection = (typeof SETTINGS_SECTIONS)[number]["id"];

export function sectionOf(param: unknown): SettingsSection {
  return SETTINGS_SECTIONS.find((s) => s.id === param)?.id ?? "general";
}

/** The job limits (Engine Spec §6.2) as Settings shows them. */
export const LIMITS = [
  {
    key: "limit_container_steps",
    get label() { return t("settings.limits.limit_container_steps.label"); },
    get help() { return t("settings.limits.limit_container_steps.help"); },
    min: 1,
    max: 64,
    automatic: true,
  },
  {
    key: "limit_pipeline_runs",
    get label() { return t("settings.limits.limit_pipeline_runs.label"); },
    get help() { return t("settings.limits.limit_pipeline_runs.help"); },
    min: 1,
    max: 4,
  },
  {
    key: "limit_ssh_per_server",
    get label() { return t("settings.limits.limit_ssh_per_server.label"); },
    get help() { return t("settings.limits.limit_ssh_per_server.help"); },
    min: 1,
    max: 8,
  },
  {
    key: "limit_git_network",
    get label() { return t("settings.limits.limit_git_network.label"); },
    get help() { return t("settings.limits.limit_git_network.help"); },
    min: 1,
    max: 16,
  },
  {
    key: "limit_discovery",
    get label() { return t("settings.limits.limit_discovery.label"); },
    get help() { return t("settings.limits.limit_discovery.help"); },
    min: 1,
    max: 8,
  },
] as const;
