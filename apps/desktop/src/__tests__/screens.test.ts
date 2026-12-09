// Every screen, checked the same way (NFR-19, NFR-20; E09-08):
// - axe finds no violations, in guided and in advanced mode;
// - in the pseudo-locale every word on screen comes from the messages, so nothing was left
//   inline (the lint rule catches templates; this catches text built in code). Dates are
//   formatted by Intl for the locale, in <time> elements, so they're left out.
import { flushPromises, mount } from "@vue/test-utils";
import axe from "axe-core";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory } from "vue-router";
import { createFakeEngine, job, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");
const { setLocale } = await import("@/i18n");
const { SETTINGS_SECTIONS } = await import("../lib/settings");

const JOB = "0190f6a0-0000-7000-8000-0000000000b1";
/** The first project the fake engine adds (see beforeEach). */
const PROJECT = "0190f6a0-0000-7000-8000-000000000101";
const SCREENS = [
  "/",
  "/projects",
  `/projects/${PROJECT}`,
  `/projects/${PROJECT}/settings`,
  "/servers",
  "/approvals",
  "/activity",
  "/activity?tab=audit",
  `/activity/jobs/${JOB}`,
  ...SETTINGS_SECTIONS.map((s) => `/settings/${s.id}`),
];

const mounted: { unmount(): void }[] = [];

beforeEach(() => {
  fake = createFakeEngine();
  fake.answers["project.add"]!({ path: "/work/hooks", workspace_id: fake.workspaces[0]!.workspace_id } as never);
  fake.answers["job.get"] = () => ({ job: job(JOB, "failed", { finished_at: "2026-12-03T10:05:00.000Z" }) });
  fake.answers["job.list"] = () => ({ jobs: [job("0190f6a0-0000-7000-8000-0000000000b2", "running")], next_before_job_id: null });
  fake.answers["runtime.detect"] = () => ({
    runtime: { state: "ready", source: "detected", product: "Docker Desktop", version: "4.50.0", api_version: "1.47", os: "linux", arch: "arm64" },
    endpoint: "unix:///var/run/docker.sock",
    selected_endpoint: null,
    candidates: [{ endpoint: "unix:///var/run/docker.sock", source: "Docker Desktop", status: "available" }],
    capabilities: {
      runtime: { product: "Docker Desktop", version: "4.50.0", api_version: "1.47" },
      checked_at: "2026-12-04T09:00:00.000Z",
      usable: true,
      capabilities: [{ id: "bind_mount", required: "yes", status: "passed" }],
    },
  });
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
  setLocale("en");
});

async function open(path: string) {
  const router = createAppRouter(createMemoryHistory());
  await router.push(path);
  await router.isReady();
  const w = mount(App, { global: { plugins: [createPinia(), router] }, attachTo: document.body });
  mounted.push(w);
  await flushPromises();
  fake.connect();
  await settle();
  await flushPromises();
  await vi.dynamicImportSettled();
  await flushPromises();
  return w;
}

async function violations() {
  const result = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
  return result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(" | ")}`);
}

describe.each(["guided", "advanced"])("every screen in %s mode", (mode) => {
  it.each(SCREENS)("%s has no axe violations", async (path) => {
    fake.settings.mode = mode;
    await open(path);
    expect(document.documentElement.dataset.mode).toBe(mode);
    expect(await violations()).toEqual([]);
  });
});

it("onboarding has no axe violations on any step", async () => {
  fake.settings.onboarding_completed = false;
  await open("/welcome");
  for (let step = 0; step < 5; step++) {
    expect(await violations(), `step ${step + 1}`).toEqual([]);
    document.querySelector<HTMLElement>("[data-onboarding=next]")?.click();
    await flushPromises();
  }
});

/**
 * Text on screen that didn't come from the messages: nodes with a word in plain ASCII and no
 * pseudo-locale marks. Data from the engine (versions, paths, IDs), what the user typed (names,
 * marked `data-user-text`) and the English support summary are left out.
 */
function untranslated(): string[] {
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const found: string[] = [];
  const DATA = /Docker Desktop|Podman|Git|linux|arm64|unix:\/\/|VELTRIX engine|test\.build/g;
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const el = n.parentElement;
    if (!el || el.closest("script, style, code, kbd, pre, time, [data-diagnostics], [data-user-text], .font-mono, [aria-hidden=true]")) continue;
    const text = n.textContent?.trim() ?? "";
    if (!text || /[⟦⟧]/.test(text)) continue;
    if (/[A-Za-z]{2,}/.test(text.replace(DATA, ""))) found.push(text);
  }
  return found;
}

describe("in the pseudo-locale", () => {
  it.each(SCREENS)("%s shows only text from the messages", async (path) => {
    setLocale("en-XA");
    await open(path);
    expect(untranslated()).toEqual([]);
  });

  it("onboarding shows only text from the messages", async () => {
    setLocale("en-XA");
    fake.settings.onboarding_completed = false;
    await open("/welcome");
    for (let step = 0; step < 5; step++) {
      expect(untranslated(), `step ${step + 1}`).toEqual([]);
      document.querySelector<HTMLElement>("[data-onboarding=next]")?.click();
      await flushPromises();
    }
  });

  it("tells assistive technology the page's language", () => {
    setLocale("en-XA");
    expect(document.documentElement.lang).toBe("en");
  });
});
