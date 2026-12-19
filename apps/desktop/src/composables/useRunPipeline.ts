// Starting a run from the desktop (E23-01, pulled into E22-01; owner decision 2026-12-19): the
// Runs tab, the Pipeline tab and the command palette share it. It runs the pipeline at the
// current branch's last commit (pipeline.run.start with no ref) and says what happened: the
// run's number, skipped because another run is active (concurrency: skip), or why not.
import { ref } from "vue";
import { toast } from "vue-sonner";
import { engine } from "@/ipc";
import { t } from "@/i18n";
import { toastError } from "@/lib/errors";

export function useRunPipeline() {
  const starting = ref(false);

  /** Starts a run of `projectId`'s pipeline; its number, or undefined when none started. */
  async function startRun(projectId: string): Promise<number | undefined> {
    starting.value = true;
    try {
      const r = await engine.call("pipeline.run.start", {}, { project_id: projectId });
      if (r.skipped) {
        toast(t("runs.start.skipped"));
        return undefined;
      }
      toast.success(t("runs.start.started", { number: r.number ?? 0 }));
      return r.number ?? undefined;
    } catch (e) {
      toastError(e, t("runs.start.failed"));
      return undefined;
    } finally {
      starting.value = false;
    }
  }

  return { starting, startRun };
}
