import type { ChangeplanGetResult } from "@veltrix/ipc-types";
import { t } from "@/i18n";

type Plan = ChangeplanGetResult;
type Step = Plan["steps"][number];

/** What each core change plan is called on screen (E26-06). */
const TEMPLATE_NAMES: Readonly<Record<string, string>> = {
  get bootstrap() { return t("servers.plans.templates.bootstrap"); },
  get "docker-host"() { return t("servers.plans.templates.docker-host"); },
  get "edge-proxy"() { return t("servers.plans.templates.edge-proxy"); },
};

export function templateName(name: string): string {
  return TEMPLATE_NAMES[name] ?? name;
}

export const PLAN_STATES: Readonly<Record<Plan["state"], string>> = {
  get draft() { return t("servers.plans.states.draft"); },
  get proposed() { return t("servers.plans.states.proposed"); },
  get approved() { return t("servers.plans.states.approved"); },
  get applying() { return t("servers.plans.states.applying"); },
  get applied() { return t("servers.plans.states.applied"); },
  get failed() { return t("servers.plans.states.failed"); },
  get rejected() { return t("servers.plans.states.rejected"); },
  get expired() { return t("servers.plans.states.expired"); },
  get invalidated() { return t("servers.plans.states.invalidated"); },
};

export const STEP_RISKS: Readonly<Record<Step["risk"], string>> = {
  get low() { return t("plan.risk.low"); },
  get medium() { return t("plan.risk.medium"); },
  get high() { return t("plan.risk.high"); },
};

export const STEP_OUTCOMES: Readonly<Record<NonNullable<Step["outcome"]>, string>> = {
  get already_satisfied() { return t("plan.outcomes.already_satisfied"); },
  get succeeded() { return t("plan.outcomes.succeeded"); },
  get failed() { return t("plan.outcomes.failed"); },
  get reversed() { return t("plan.outcomes.reversed"); },
};
