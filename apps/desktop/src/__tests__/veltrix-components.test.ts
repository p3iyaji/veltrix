import { flushPromises, mount } from "@vue/test-utils";
import { EngineError } from "@veltrix/ipc-client";
import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import {
  ConfirmBar,
  EvidenceLink,
  ExplainPanel,
  ExternalLink,
  NextActionCard,
  StatusBadge,
  StepTimeline,
  type TimelineStep,
} from "@/components/veltrix";
import { engine } from "@/ipc";
import { regions, resetAnnouncer } from "@/lib/announcer";

vi.mock("@/ipc", () => ({ engine: { openExternal: vi.fn() } }));
const toastError = vi.hoisted(() => vi.fn());
vi.mock("vue-sonner", () => ({ toast: { error: toastError } }));

beforeEach(() => {
  setActivePinia(createPinia());
  vi.mocked(engine.openExternal).mockReset().mockResolvedValue(true);
  toastError.mockReset();
  document.body.innerHTML = "";
});

describe("StatusBadge", () => {
  it.each([
    ["passed", "Passed", "text-success"],
    ["failed", "Failed", "text-danger"],
    ["warning", "Warning", "text-warning"],
    ["not_run", "Not run", "text-neutral"],
    ["unknown", "Unknown", "text-info"],
  ] as const)("shows %s with an icon, a label and its colour", (status, label, colour) => {
    const w = mount(StatusBadge, { props: { status } });
    expect(w.text()).toBe(label);
    expect(w.classes()).toContain(colour);
    expect(w.find("svg").attributes("aria-hidden")).toBe("true");
  });

  it("never gives Not run or Unknown the success colour", () => {
    for (const status of ["not_run", "unknown"] as const) {
      expect(mount(StatusBadge, { props: { status } }).classes().join(" ")).not.toContain("success");
    }
  });

  it("takes a label that says more", () => {
    expect(mount(StatusBadge, { props: { status: "passed", label: "Tests passed" } }).text()).toBe("Tests passed");
  });
});

describe("StepTimeline", () => {
  const steps: TimelineStep[] = [
    { id: "a", label: "Sent release", state: "done", detail: "184 MB" },
    { id: "b", label: "Switching traffic", state: "running", progress: 40 },
    { id: "c", label: "Final health check", state: "pending" },
  ];

  it("is a list that marks the current step and says each state", () => {
    const w = mount(StepTimeline, { props: { steps, label: "Deployment steps" } });
    expect(w.find("ol").attributes("aria-label")).toBe("Deployment steps");
    const items = w.findAll("li");
    expect(items.map((li) => li.attributes("aria-current"))).toEqual([undefined, "step", undefined]);
    expect(items[0]!.text()).toContain("(done)");
    expect(items[1]!.text()).toContain("(in progress)");
    expect(items[2]!.text()).toContain("(not started)");
    expect(w.find("[role=progressbar]").attributes("aria-valuenow")).toBe("40");
  });

  it("announces state changes, not other updates", async () => {
    resetAnnouncer();
    const w = mount(StepTimeline, { props: { steps } });
    const live = () => regions.polite.text;
    expect(live()).toBe("");

    await w.setProps({ steps: steps.map((s) => (s.id === "b" ? { ...s, progress: 80, detail: "half way" } : s)) });
    await nextTick();
    expect(live()).toBe("");

    await w.setProps({
      steps: steps.map((s) =>
        s.id === "b" ? { ...s, state: "done" } : s.id === "c" ? { ...s, state: "running" } : s,
      ),
    });
    await nextTick();
    expect(live()).toBe("Switching traffic: done. Final health check: in progress");
  });
});

describe("EvidenceLink", () => {
  it("names the file and line and asks to open it", async () => {
    const w = mount(EvidenceLink, { props: { path: "config/database.php", line: 18 } });
    expect(w.text()).toBe("config/database.php:18");
    expect(w.attributes("aria-label")).toBe("Open config/database.php, line 18");
    await w.trigger("click");
    expect(w.emitted("open")).toEqual([[{ path: "config/database.php", line: 18, column: undefined }]]);
  });

  it("works without a line", () => {
    const w = mount(EvidenceLink, { props: { path: ".env.example" } });
    expect(w.text()).toBe(".env.example");
    expect(w.attributes("aria-label")).toBe("Open .env.example");
  });
});

describe("NextActionCard", () => {
  it("is a section named by its title, with one action", async () => {
    const w = mount(NextActionCard, {
      props: { title: "Promote release #42 to production", actionLabel: "Review and promote…", production: true },
      slots: { default: "<p>readiness</p>" },
    });
    const id = w.find("h2").attributes("id");
    expect(w.attributes("aria-labelledby")).toBe(id);
    expect(w.text()).toContain("Next");
    expect(w.text()).toContain("readiness");
    const button = w.find("button");
    expect(button.classes()).toContain("bg-env-production-action");
    await button.trigger("click");
    expect(w.emitted("action")).toHaveLength(1);
  });

  it("uses the ordinary primary button outside production", () => {
    const w = mount(NextActionCard, { props: { title: "Add a server", actionLabel: "Add a server" } });
    expect(w.find("button").classes()).toContain("bg-primary");
  });
});

describe("ConfirmBar", () => {
  const props = { message: "Discard your changes?", confirmLabel: "Discard" };

  it("is a group named by its message", () => {
    const w = mount(ConfirmBar, { props });
    expect(w.attributes("role")).toBe("group");
    expect(w.find(`#${w.attributes("aria-labelledby")}`).text()).toBe("Discard your changes?");
  });

  it("starts on Confirm, or on Cancel when destructive", () => {
    const plain = mount(ConfirmBar, { props, attachTo: document.body });
    expect(document.activeElement?.textContent?.trim()).toBe("Discard");
    plain.unmount();
    const danger = mount(ConfirmBar, { props: { ...props, tone: "danger" }, attachTo: document.body });
    expect(document.activeElement?.textContent?.trim()).toBe("Cancel");
    danger.unmount();
  });

  it("confirms, cancels, and cancels on Escape", async () => {
    const w = mount(ConfirmBar, { props: { ...props, autofocus: false } });
    await w.find("[data-action=confirm]").trigger("click");
    await w.find("[data-action=cancel]").trigger("click");
    await w.trigger("keydown", { key: "Escape" });
    expect(w.emitted("confirm")).toHaveLength(1);
    expect(w.emitted("cancel")).toHaveLength(2);
  });

  it("does nothing while busy", async () => {
    const w = mount(ConfirmBar, { props: { ...props, busy: true, autofocus: false } });
    expect(w.attributes("aria-busy")).toBe("true");
    expect(w.findAll("button").every((b) => b.attributes("disabled") !== undefined)).toBe(true);
    await w.trigger("keydown", { key: "Escape" });
    expect(w.emitted("cancel")).toBeUndefined();
  });
});

describe("ExplainPanel", () => {
  it("shows more on request", async () => {
    const w = mount(ExplainPanel, {
      slots: { default: "Short answer.", more: "<p>The longer story.</p>" },
      attachTo: document.body,
    });
    const toggle = w.find("button[aria-controls]");
    const more = w.find(`#${toggle.attributes("aria-controls")}`);
    expect(toggle.attributes("aria-expanded")).toBe("false");
    expect(more.isVisible()).toBe(false);
    await toggle.trigger("click");
    expect(toggle.attributes("aria-expanded")).toBe("true");
    expect(more.isVisible()).toBe(true);
    expect(toggle.text()).toBe("Show less");
  });

  it("has no toggle without more to say", () => {
    const w = mount(ExplainPanel, { slots: { default: "Short answer." } });
    expect(w.find("button").exists()).toBe(false);
  });
});

describe("ExternalLink", () => {
  it("asks the core to open the link instead of navigating", async () => {
    const w = mount(ExternalLink, { props: { href: "https://example.com/guide" }, slots: { default: "Guide" } });
    expect(w.attributes("href")).toBe("https://example.com/guide");
    expect(w.text()).toContain("(opens in your browser)");
    const click = new MouseEvent("click", { cancelable: true, bubbles: true });
    w.element.dispatchEvent(click);
    await flushPromises();
    expect(click.defaultPrevented).toBe(true);
    expect(engine.openExternal).toHaveBeenCalledWith("https://example.com/guide");
    expect(toastError).not.toHaveBeenCalled();
  });

  it("says so when the core refuses", async () => {
    vi.mocked(engine.openExternal).mockRejectedValue(
      new EngineError({
        code: -32000,
        message: "only secure web links (https:) can be opened",
        data: { code: "LINK_NOT_ALLOWED", message: "only secure web links (https:) can be opened", retryable: false, explanation_id: "link.not_allowed" },
      }),
    );
    const w = mount(ExternalLink, { props: { href: "http://example.com/" }, slots: { default: "Plain" } });
    await w.trigger("click");
    await flushPromises();
    // The catalogue's explanation, not the technical message (E09-10).
    expect(toastError).toHaveBeenCalledWith("The link couldn't be opened", {
      description:
        "This link can't be opened. VELTRIX opens only secure web links (https:), without a user name or password in them. Copy the address and open it yourself if you trust it.",
    });
  });
});
