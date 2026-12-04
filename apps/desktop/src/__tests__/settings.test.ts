import { flushPromises, mount } from "@vue/test-utils";
import { EngineError } from "@veltrix/ipc-client";
import axe from "axe-core";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory } from "vue-router";
import { createFakeEngine, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");
const { SETTINGS_SECTIONS } = await import("../lib/settings");

const mounted: { unmount(): void }[] = [];

async function open(section = "general") {
  const router = createAppRouter(createMemoryHistory());
  await router.push(`/settings/${section}`);
  await router.isReady();
  const w = mount(App, { global: { plugins: [createPinia(), router] }, attachTo: document.body });
  mounted.push(w);
  await flushPromises();
  fake.connect();
  await settle();
  await flushPromises();
  await vi.dynamicImportSettled();
  await flushPromises();
  return { w, router };
}

const $ = <T extends Element = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const byText = (sel: string, text: string) =>
  [...document.querySelectorAll<HTMLElement>(sel)].find((e) => e.textContent?.trim() === text);
const lastSet = () => fake.calls.filter((c) => c.method === "settings.set").at(-1);

beforeEach(() => {
  fake = createFakeEngine();
  fake.answers["runtime.detect"] = () => ({
    runtime: { state: "ready", source: "detected", product: "Docker Desktop", version: "4.50.0", api_version: "1.47", os: "linux", arch: "arm64" },
    endpoint: "unix:///var/run/docker.sock",
    selected_endpoint: null,
    candidates: [
      { endpoint: "unix:///var/run/docker.sock", source: "Docker Desktop", status: "available" },
      {
        endpoint: "unix:///tmp/podman.sock",
        source: "Podman",
        status: "available",
        info: { product: "Podman", version: "5.3.0", api_version: "1.41", os: "linux", arch: "arm64" },
      },
    ],
    capabilities: {
      runtime: { product: "Docker Desktop", version: "4.50.0", api_version: "1.47" },
      checked_at: "2026-12-04T09:00:00.000Z",
      usable: true,
      capabilities: [
        { id: "bind_mount", required: "yes", status: "passed" },
        { id: "cross_platform", required: "cross_target", status: "not_run" },
      ],
    },
  });
  fake.answers["engine.debug_logging"] = (input: { enabled: boolean }) => ({
    level: input.enabled ? "debug" : "info",
    debug_until: input.enabled ? "2026-12-04T10:00:00.000Z" : null,
  });
  localStorage.clear();
  delete document.documentElement.dataset.theme;
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

describe("settings", () => {
  it("lists every section from the sitemap and has no axe violations in any", async () => {
    const { router } = await open();
    const links = [...document.querySelectorAll("nav[aria-label='Settings sections'] a")].map((a) => a.textContent?.trim());
    expect(links).toEqual([
      "General",
      "Mode",
      "Container runtime",
      "Git",
      "Security",
      "Updates & catalogue",
      "Privacy",
      "Notifications",
      "Diagnostics",
      "About",
    ]);
    for (const s of SETTINGS_SECTIONS) {
      await router.push(`/settings/${s.id}`);
      await flushPromises();
      await settle();
      await flushPromises();
      expect($("#section-title")!.textContent?.trim()).toBe(s.title);
      expect($(`[data-section=${s.id}]`)!.getAttribute("aria-current")).toBe("page");
      const result = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
      expect(result.violations.map((v) => `${s.id} ${v.id}: ${v.nodes.map((n) => n.html).join(" | ")}`)).toEqual([]);
    }
    expect(document.title).toBe("Settings · VELTRIX");
  });

  it("changes the theme at once and remembers it", async () => {
    await open();
    $<HTMLButtonElement>("#theme-dark")!.click();
    await flushPromises();
    expect(lastSet()?.input).toEqual({ values: { theme: "dark" } });
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(localStorage.getItem("veltrix.theme")).toBe("dark");
  });

  it("saves the job limits together, and only valid ones", async () => {
    await open();
    const save = () => byText("button", "Save limits") as HTMLButtonElement;
    expect(save().disabled).toBe(true);
    const git = $<HTMLInputElement>("#limit_git_network")!;
    git.value = "99";
    git.dispatchEvent(new Event("input"));
    await flushPromises();
    expect(git.getAttribute("aria-invalid")).toBe("true");
    expect(save().disabled).toBe(true);
    git.value = "8";
    git.dispatchEvent(new Event("input"));
    await flushPromises();
    save().click();
    await flushPromises();
    expect(lastSet()?.input).toEqual({
      values: {
        limit_container_steps: null,
        limit_pipeline_runs: 1,
        limit_ssh_per_server: 2,
        limit_git_network: 8,
        limit_discovery: 2,
      },
    });
  });

  it("turns device authentication off only through the confirmed operation", async () => {
    fake.answers["settings.security.set"] = (input: { device_auth: boolean }) => {
      fake.settings.device_auth = input.device_auth;
      return { settings: { ...fake.settings } };
    };
    await open("security");
    const toggle = $<HTMLButtonElement>("[data-setting=device_auth]")!;
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    toggle.click();
    await flushPromises();
    expect(fake.calls.at(-1)).toMatchObject({ method: "settings.security.set", input: { device_auth: false } });
    expect(fake.methods()).not.toContain("settings.set");
    expect(toggle.getAttribute("aria-checked")).toBe("false");

    // The user cancels the native dialog: nothing changes.
    fake.answers["settings.security.set"] = () => {
      throw new EngineError({ code: -32000, message: "declined", data: { code: "CONFIRM_DECLINED", message: "the action was not confirmed" } } as never);
    };
    toggle.click();
    await flushPromises();
    expect(toggle.getAttribute("aria-checked")).toBe("false");
    expect(document.body.textContent).toContain("Device authentication wasn't changed");
  });

  it("shows the runtime in use and lets you choose another", async () => {
    fake.answers["runtime.select"] = (input: { endpoint: string | null }) => ({
      ...(fake.answers["runtime.detect"] as () => Record<string, unknown>)(),
      selected_endpoint: input.endpoint,
    });
    fake.answers["runtime.check"] = () => ({ job_id: "0190f6a0-0000-7000-8000-0000000000c2", state: "queued" });
    fake.answers["job.get"] = () => ({ job: { state: "succeeded" } });
    await open("runtime");
    expect($("[data-runtime=in-use]")!.textContent).toContain("Docker Desktop 4.50.0");
    expect(document.body.textContent).toContain("Sharing your project folder");
    (byText("button", "Use") as HTMLButtonElement).click();
    await flushPromises();
    expect(fake.calls.find((c) => c.method === "runtime.select")?.input).toEqual({ endpoint: "unix:///tmp/podman.sock" });
  });

  it("copies a summary without paths and switches detailed logging", async () => {
    await open("diagnostics");
    const summary = $("[data-diagnostics=summary]")!.textContent!;
    expect(summary).toContain("VELTRIX engine 0.1.0");
    expect(summary).toContain("Runtime: ready Docker Desktop 4.50.0");
    expect(summary).not.toContain("docker.sock");
    byText("h3", "Detailed logging")!.parentElement!.parentElement!.querySelector<HTMLButtonElement>("button[role=switch]")!.click();
    await flushPromises();
    expect(fake.calls.find((c) => c.method === "engine.debug_logging")?.input).toEqual({ enabled: true });
  });
});
