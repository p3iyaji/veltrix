/**
 * Guided terms (UX §11.3; E09-07): what guided mode calls a technical term. Advanced mode
 * uses the technical term. `<GuidedTerm>` shows the one for the mode in effect, with the
 * other in a tooltip.
 */
export const TERMS = {
  digest: { technical: "Digest", guided: "Release fingerprint" },
  artefact: { technical: "Artefact", guided: "Release package" },
  stage: { technical: "Pipeline stage", guided: "Step" },
  dag: { technical: "DAG", guided: "Order of steps" },
  change_plan: { technical: "Change plan", guided: "Server changes to approve" },
  host_key: { technical: "Host key", guided: "Server identity" },
  reverse_proxy: { technical: "Reverse proxy (Caddy)", guided: "Web gateway (Caddy)" },
  migration: { technical: "Migration", guided: "Database update" },
  release_task: { technical: "Release task", guided: "Command run on each release" },
  egress: { technical: "Egress", guided: "Internet access" },
  readiness_report: { technical: "Readiness report", guided: "Pre-flight check" },
} as const satisfies Record<string, { technical: string; guided: string }>;

export type TermId = keyof typeof TERMS;
