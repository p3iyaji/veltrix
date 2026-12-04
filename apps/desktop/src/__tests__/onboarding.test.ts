import { flushPromises, mount } from "@vue/test-utils";
import axe from "axe-core";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory } from "vue-router";
import { createFakeEngine, READY_GUIDE, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");

const CHECK_JOB = "0190f6a0-0000-7000-8000-0000000000c1";
const mounted: { unmount(): void }[] = [];

async function mountApp(path = "/") {
  const router = createAppRouter(createMemoryHistory());
  await router.push(path);
  await router.isReady();
  const w = mount(App, { global: { plugins: [createPinia(), router] }, attachTo: document.body });
  mounted.push(w);
  await flushPromises();
  fake.connect();
  await settle();
  await flushPromises();
  // The redirect to onboarding loads its view lazily.
  await vi.dynamicImportSettled();
  await flushPromises();
  return { w, router };
}

const heading = () => document.querySelector("main h1")?.textContent?.trim();
async function next() {
  document.querySelector<HTMLButtonElement>("[data-onboarding=next]")!.click();
  await flushPromises();
}
async function noViolations() {
  const result = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
  expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(" | ")}`)).toEqual([]);
}

beforeEach(() => {
  fake = createFakeEngine();
  fake.settings.onboarding_completed = false;
  localStorage.clear();
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

describe("onboarding", () => {
  it("opens on first run, without the shell, and never once it's finished", async () => {
    const { router } = await mountApp("/projects");
    expect(router.currentRoute.value.name).toBe("onboarding");
    expect(heading()).toBe("Welcome to VELTRIX");
    expect(document.querySelector("nav[aria-label=Main]")).toBeNull();
    expect(document.title).toBe("Welcome · VELTRIX");

    for (const w of mounted.splice(0)) w.unmount();
    fake = createFakeEngine();
    const again = await mountApp("/projects");
    expect(again.router.currentRoute.value.name).toBe("projects");
  });

  it("walks through the steps and saves the choices together at the end", async () => {
    const { router } = await mountApp();
    await noViolations();

    await next();
    expect(heading()).toBe("Check your computer");
    expect(document.activeElement?.textContent?.trim()).toBe("Check your computer");
    const checks = [...document.querySelectorAll("[data-check]")].map((li) => [
      li.getAttribute("data-check"),
      li.querySelector("p")?.textContent?.trim(),
    ]);
    expect(checks).toEqual([
      ["git", "Git 2.47.0 found"],
      ["runtime", "Docker Desktop 4.50.0 can run builds and tests"],
      ["keychain", "Your secrets will be kept encrypted, with the key in your keychain"],
    ]);
    expect(document.querySelector("[data-onboarding=next]")!.textContent?.trim()).toBe("Continue");
    await noViolations();

    await next();
    expect(heading()).toBe("Privacy");
    const telemetry = document.querySelector<HTMLButtonElement>("#telemetry")!;
    expect(telemetry.getAttribute("aria-checked")).toBe("false");
    await noViolations();

    await next();
    expect(heading()).toBe("Device authentication");
    expect(document.querySelector("[data-device-auth=on]")?.textContent).toContain("Touch ID or your Mac's password");
    await noViolations();

    await next();
    expect(heading()).toBe("How VELTRIX talks to you");
    expect(document.querySelector<HTMLButtonElement>("#mode-guided")!.getAttribute("aria-checked")).toBe("true");
    await noViolations();
    document.querySelector<HTMLButtonElement>("#mode-advanced")!.click();
    await flushPromises();

    expect(fake.methods()).not.toContain("settings.set");
    document.querySelector<HTMLButtonElement>("[data-onboarding=finish]")!.click();
    await flushPromises();
    const set = fake.calls.find((c) => c.method === "settings.set")!;
    expect(set.input).toEqual({ values: { telemetry: false, mode: "advanced", onboarding_completed: true } });
    expect(router.currentRoute.value.name).toBe("home");
    expect(document.querySelector("nav[aria-label=Main]")).not.toBeNull();
  });

  it("runs the capability check when the runtime hasn't been checked, and explains failures", async () => {
    let guide: Record<string, unknown> = { ...READY_GUIDE, state: "unchecked", title: "Docker Desktop hasn't been checked" };
    fake.answers["runtime.guide"] = () => guide;
    fake.answers["runtime.check"] = () => ({ job_id: CHECK_JOB, state: "queued", stream: `job/${CHECK_JOB}` });
    fake.answers["job.get"] = () => ({ job: { job_id: CHECK_JOB, state: "running" } });
    fake.answers["engine.status"] = () => ({
      state: "ready",
      active_jobs: 0,
      engine_version: "0.1.0",
      protocol: "1.0",
      log_level: "info",
      vault: { state: "unavailable", code: "VAULT_KEYCHAIN_UNAVAILABLE" },
      git: { state: "unavailable", code: "GIT_NOT_INSTALLED", guidance: ["homebrew"] },
      runtime: { state: "ready", product: "Docker Desktop", version: "4.50.0" },
    });
    await mountApp();
    await next();
    expect(fake.methods()).toContain("runtime.check");
    expect(document.querySelector("[data-check=runtime]")!.textContent).toContain("Checking what the runtime can do…");

    guide = {
      ...READY_GUIDE,
      state: "unusable",
      title: "Docker Desktop can't share your project folder",
      explanation: "Builds need to see your code.",
      fixes: [
        {
          capability: "bind_mount",
          required: "yes",
          guidance: "file_sharing",
          title: "Share the VELTRIX data folder",
          detail: "Docker Desktop shares only some folders with its VM.",
          steps: ["Open Docker Desktop settings", "Add the folder under File sharing"],
        },
      ],
    };
    fake.emit(`job/${CHECK_JOB}`, "state", { state: "succeeded", from: "running" });
    await settle();
    await flushPromises();
    const runtime = document.querySelector("[data-check=runtime]")!;
    expect(runtime.textContent).toContain("Docker Desktop can't share your project folder");
    expect(runtime.textContent).toContain("Add the folder under File sharing");
    expect(document.querySelector("[data-check=git]")!.textContent).toContain("Or, with Homebrew: brew install git.");
    expect(document.querySelector("[data-check=keychain]")!.textContent).toContain("Failed");
    expect(document.querySelector("[data-onboarding=next]")!.textContent?.trim()).toBe("Continue anyway");
    await noViolations();

    const before = fake.methods().filter((m) => m === "runtime.check").length;
    [...document.querySelectorAll("button")].find((b) => b.textContent?.includes("Check again"))!.click();
    await flushPromises();
    expect(fake.methods().filter((m) => m === "runtime.check").length).toBe(before + 1);
  });

  it("says when this computer can't do device authentication", async () => {
    fake.setDeviceAuth({ supported: false, method: "polkit", reason: "the VELTRIX polkit action isn't installed" });
    await mountApp();
    await next();
    await next();
    await next();
    const box = document.querySelector("[data-device-auth=unavailable]")!;
    expect(box.textContent).toContain("Not available on this computer");
    expect(box.textContent).toContain(".deb or .rpm package");
  });
});
