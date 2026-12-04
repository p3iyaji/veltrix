// Error explanations (UX §11.2, FR-15 rule 4; E09-10).
import { flushPromises, mount } from "@vue/test-utils";
import { EngineError } from "@veltrix/ipc-client";
import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";
import catalogue from "../../../../schemas/ipc/error-catalogue.json";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { explain, explanationIdOf, toastError } from "@/lib/errors";
import { useSettingsStore } from "@/stores/settings";

vi.mock("@/ipc", () => ({ engine: {} }));
const toastSpy = vi.hoisted(() => vi.fn());
vi.mock("vue-sonner", () => ({ toast: { error: toastSpy } }));

function engineError(code: string, extra: Record<string, unknown> = {}) {
  return new EngineError({
    code: -32000,
    message: "technical",
    data: { code, message: "the technical message", retryable: true, explanation_id: explanationIdOf(code), ...extra },
  } as never);
}

beforeEach(() => {
  setActivePinia(createPinia());
  toastSpy.mockReset();
});

describe("explain", () => {
  it("has an explanation for every catalogue code, by explanation_id", () => {
    for (const [code, entry] of Object.entries(catalogue.errors)) {
      expect(explanationIdOf(code)).toBe(entry.explanation_id);
      const x = explain(engineError(code));
      expect([x.known, x.title, x.why, x.fix]).toEqual([true, entry.title, entry.why, entry.fix]);
    }
  });

  it("keeps the details: code, correlation ID, the technical message and whether a retry can help", () => {
    const x = explain(engineError("ENGINE_STARTING", { correlation_id: "0190f6a0-0000-7000-8000-000000000001" }));
    expect(x).toMatchObject({
      code: "ENGINE_STARTING",
      correlationId: "0190f6a0-0000-7000-8000-000000000001",
      message: "the technical message",
      retryable: true,
    });
  });

  it("finds the explanation from the code when explanation_id is missing", () => {
    const x = explain(engineError("JOB_NOT_FOUND", { explanation_id: undefined }));
    expect(x.title).toBe("That job doesn't exist");
  });

  it("says something went wrong, with the message, for anything else", () => {
    for (const e of [new Error("fetch failed"), engineError("BRAND_NEW_CODE"), "a string"]) {
      const x = explain(e);
      expect([x.known, x.title]).toEqual([false, "Something went wrong"]);
    }
    expect(explain(new Error("fetch failed")).message).toBe("fetch failed");
  });
});

it("toastError puts what failed first, then what happened, why and what to do", () => {
  toastError(engineError("JOB_NOT_FOUND"), "The job couldn't be cancelled");
  expect(toastSpy).toHaveBeenCalledWith("The job couldn't be cancelled", {
    description: "That job doesn't exist. It may have been removed by retention. Refresh the list.",
  });
  toastError(engineError("JOB_NOT_FOUND"));
  expect(toastSpy).toHaveBeenLastCalledWith("That job doesn't exist", {
    description: "It may have been removed by retention. Refresh the list.",
  });
});

describe("ErrorExplanation", () => {
  const show = () =>
    mount(ErrorExplanation, {
      props: { error: engineError("JOB_NOT_FOUND", { correlation_id: "0190f6a0-0000-7000-8000-000000000002" }) },
      attachTo: document.body,
    });

  it("explains first and hides the details in guided mode", async () => {
    const w = show();
    expect(w.attributes("role")).toBe("alert");
    expect(w.text()).toContain("That job doesn't exist");
    expect(w.text()).toContain("Refresh the list.");
    const toggle = w.find("button[aria-controls]");
    expect(toggle.attributes("aria-expanded")).toBe("false");
    expect(w.find("dl").isVisible()).toBe(false);
    await toggle.trigger("click");
    expect(w.find("dl").isVisible()).toBe(true);
    expect(w.find("dl").text()).toContain("JOB_NOT_FOUND");
    expect(w.find("dl").text()).toContain("0190f6a0-0000-7000-8000-000000000002");
    expect(w.find("dl").text()).toContain("the technical message");
    w.unmount();
  });

  it("shows the details first in advanced mode", async () => {
    useSettingsStore().settings = { mode: "advanced" } as never;
    await flushPromises();
    const w = show();
    expect(w.find("button[aria-controls]").attributes("aria-expanded")).toBe("true");
    expect(w.find("dl").isVisible()).toBe(true);
    const parts = w.findAll(".order-1, .order-2").map((p) => [p.classes("order-1"), p.find("dl").exists()]);
    expect(parts).toContainEqual([true, true]);
    w.unmount();
  });
});
