// What onboarding checks before the first project (UX S-01, F-1): Git, a container runtime
// that can run builds, and the system keychain that holds the vault key. Each check becomes a
// row with a status, a one-line summary and, when something's wrong, what to do.
import type { EngineStatusResult, GitStatus, RuntimeGuideResult } from "@veltrix/ipc-types";
import type { CheckStatus } from "@/components/veltrix/status";
import { t } from "@/i18n";

export interface Prerequisite {
  id: "git" | "runtime" | "keychain";
  title: string;
  /** `running` while it is being checked. */
  status: CheckStatus | "running";
  summary: string;
  /** What's wrong and why it matters, when it isn't passed. */
  why?: string;
  /** What to do, one step per entry. */
  steps?: string[];
}

type GitGuidance = NonNullable<GitStatus["guidance"]>[number];

/** How to install Git, by the engine's guidance keys (GitStatus.guidance). */
export function gitGuidance(key: GitGuidance, update = false): string {
  switch (key) {
    case "xcode_command_line_tools":
      return update ? t("checks.git.update.xcode_command_line_tools") : t("checks.git.install.xcode_command_line_tools");
    case "homebrew":
      return update ? t("checks.git.update.homebrew") : t("checks.git.install.homebrew");
    case "git_for_windows":
      return update ? t("checks.git.update.git_for_windows") : t("checks.git.install.git_for_windows");
    case "winget":
      return update ? t("checks.git.update.winget") : t("checks.git.install.winget");
    case "package_manager":
      return update ? t("checks.git.update.package_manager") : t("checks.git.install.package_manager");
  }
}

export function gitRow(git: GitStatus | undefined): Prerequisite {
  const title = t("checks.git.title");
  if (!git || git.state === "checking") return { id: "git", title, status: "running", summary: t("checks.git.looking") };
  const version = git.version ?? "none";
  if (git.state === "ready") return { id: "git", title, status: "passed", summary: t("checks.git.found", { version }) };
  const tooOld = git.code === "GIT_TOO_OLD";
  return {
    id: "git",
    title,
    status: "failed",
    summary: tooOld ? t("checks.git.tooOld", { version }) : t("checks.git.missing"),
    why: tooOld ? t("checks.git.whyTooOld") : t("checks.git.whyMissing"),
    steps: [...(git.guidance ?? []).map((g) => gitGuidance(g, tooOld)), t("checks.thenCheckAgain")],
  };
}

export function runtimeRow(guide: RuntimeGuideResult | undefined, checking: boolean): Prerequisite {
  const title = t("checks.runtime.title");
  if (checking || !guide) {
    return {
      id: "runtime",
      title,
      status: "running",
      summary: checking ? t("checks.runtime.checking") : t("checks.runtime.looking"),
    };
  }
  const runtime = guide.runtime ? `${guide.runtime.product} ${guide.runtime.version}` : "";
  switch (guide.state) {
    case "ready":
      return { id: "runtime", title, status: "passed", summary: t("checks.runtime.ready", { runtime }) };
    case "unchecked":
      return { id: "runtime", title, status: "not_run", summary: t("checks.runtime.unchecked", { runtime }), why: guide.explanation };
    case "missing":
    case "too_old":
      return {
        id: "runtime",
        title,
        status: "failed",
        summary: guide.title,
        why: guide.explanation,
        steps: [guide.options.length ? t("checks.runtime.installOne") : t("checks.thenCheckAgain")],
      };
    case "unusable":
      return {
        id: "runtime",
        title,
        status: "failed",
        summary: guide.title,
        why: guide.explanation,
        steps: guide.fixes.length ? undefined : [t("checks.thenCheckAgain")],
      };
  }
}

export function keychainRow(vault: EngineStatusResult["vault"] | undefined): Prerequisite {
  const title = t("checks.keychain.title");
  if (!vault) return { id: "keychain", title, status: "running", summary: t("checks.keychain.opening") };
  if (vault.state === "ready") return { id: "keychain", title, status: "passed", summary: t("checks.keychain.ready") };
  return {
    id: "keychain",
    title,
    status: "failed",
    summary: t("checks.keychain.missing"),
    why: t("checks.keychain.why"),
    steps: [t("checks.keychain.fix")],
  };
}

/** Whether everything onboarding checks has passed. */
export function allPassed(rows: Prerequisite[]): boolean {
  return rows.every((r) => r.status === "passed");
}
