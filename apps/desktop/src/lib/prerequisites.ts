// What onboarding checks before the first project (UX S-01, F-1): Git, a container runtime
// that can run builds, and the system keychain that holds the vault key. Each check becomes a
// row with a status, a one-line summary and, when something's wrong, what to do.
import type { EngineStatusResult, GitStatus, RuntimeGuideResult } from "@veltrix/ipc-types";
import type { CheckStatus } from "@/components/veltrix/status";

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

/** How to install Git, by the engine's guidance keys (GitStatus.guidance). */
export const GIT_GUIDANCE: Record<NonNullable<GitStatus["guidance"]>[number], string> = {
  xcode_command_line_tools: "Install Apple's Command Line Tools: run xcode-select --install in Terminal.",
  homebrew: "Or, with Homebrew: brew install git.",
  git_for_windows: "Install Git for Windows.",
  winget: "Or, in a terminal: winget install --id Git.Git -e.",
  package_manager: "Install Git with your distribution's package manager, for example sudo apt install git.",
};

const named = (what: string, version?: string) => (version ? `${what} ${version}` : what);

export function gitRow(git: GitStatus | undefined): Prerequisite {
  const title = "Git";
  if (!git || git.state === "checking") return { id: "git", title, status: "running", summary: "Looking for Git…" };
  if (git.state === "ready") return { id: "git", title, status: "passed", summary: `${named("Git", git.version)} found` };
  const tooOld = git.code === "GIT_TOO_OLD";
  return {
    id: "git",
    title,
    status: "failed",
    summary: tooOld ? `${named("Git", git.version)} is too old` : "Git isn't installed",
    why: tooOld ? "VELTRIX needs Git 2.34 or later to read and change your code." : "VELTRIX uses Git to read and change your code.",
    steps: [
      ...(git.guidance ?? []).map((g) => (tooOld ? GIT_GUIDANCE[g].replace("Install", "Update") : GIT_GUIDANCE[g])),
      "Then choose Check again.",
    ],
  };
}

export function runtimeRow(guide: RuntimeGuideResult | undefined, checking: boolean): Prerequisite {
  const title = "Container runtime";
  if (checking || !guide) {
    return { id: "runtime", title, status: "running", summary: checking ? "Checking what the runtime can do…" : "Looking for a container runtime…" };
  }
  const found = guide.runtime ? `${guide.runtime.product} ${guide.runtime.version}` : undefined;
  switch (guide.state) {
    case "ready":
      return { id: "runtime", title, status: "passed", summary: `${found} can run builds and tests` };
    case "unchecked":
      return { id: "runtime", title, status: "not_run", summary: `${found} found; not checked yet`, why: guide.explanation };
    case "missing":
    case "too_old":
      return {
        id: "runtime",
        title,
        status: "failed",
        summary: guide.title,
        why: guide.explanation,
        steps: guide.options.length ? ["Install one of the runtimes below, start it, then choose Check again."] : ["Then choose Check again."],
      };
    case "unusable":
      return {
        id: "runtime",
        title,
        status: "failed",
        summary: guide.title,
        why: guide.explanation,
        steps: guide.fixes.length ? undefined : ["Then choose Check again."],
      };
  }
}

export function keychainRow(vault: EngineStatusResult["vault"] | undefined): Prerequisite {
  const title = "System keychain";
  if (!vault) return { id: "keychain", title, status: "running", summary: "Opening the keychain…" };
  if (vault.state === "ready") return { id: "keychain", title, status: "passed", summary: "Your secrets will be kept encrypted, with the key in your keychain" };
  return {
    id: "keychain",
    title,
    status: "failed",
    summary: "The keychain isn't available",
    why: "VELTRIX keeps the key to your secrets in the system keychain. Until it's available, secrets can't be saved or used.",
    steps: ["Unlock your keychain (on Linux, start your desktop's keyring), then restart VELTRIX."],
  };
}

/** Whether everything onboarding checks has passed. */
export function allPassed(rows: Prerequisite[]): boolean {
  return rows.every((r) => r.status === "passed");
}
