// Updates (FR-26; E10-04): checks on the chosen channel, one notice per version, never
// installing on its own, and Settings › Updates.
import { flushPromises, mount } from "@vue/test-utils";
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

const mounted: { unmount(): void }[] = [];

beforeEach(() => {
  fake = createFakeEngine();
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

async function open(path = "/settings/updates") {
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
  return router;
}

const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
const checks = () => fake.calls.filter((c) => c.method === "update_check");

describe("checking", () => {
  it("checks the chosen channel when the engine connects, and says when it's up to date", async () => {
    await open();
    expect(checks().map((c) => c.input)).toEqual([{ channel: "stable" }]);
    expect($("[data-updates=current]")?.textContent).toContain("You have the latest version.");
  });

  it("doesn't check when updates are off", async () => {
    fake.settings.updates_enabled = false;
    await open("/");
    expect(checks()).toEqual([]);
  });

  it("posts one notice per new version, linking to Settings › Updates", async () => {
    fake.setUpdate({ version: "0.2.0", notes: "Faster builds." });
    await open("/");
    const notices = () => [...document.querySelectorAll("[data-shell=notifications]")];
    expect(notices()).toHaveLength(1);
    $("[data-shell=notifications]")!.click();
    await flushPromises();
    expect(document.body.textContent).toContain("VELTRIX 0.2.0 is available");
    const link = [...document.querySelectorAll("a")].find((a) => a.textContent?.trim() === "Open");
    expect(link?.getAttribute("href")).toContain("/settings/updates");
  });

  it("says plainly when this build can't update itself", async () => {
    fake.setUpdate(undefined, { configured: false });
    await open();
    expect($("[data-updates=unconfigured]")?.textContent).toContain("can't update itself");
    expect($("[data-setting=updates_enabled]")).toBeNull();
  });
});

describe("Settings › Updates", () => {
  it("shows the update and its notes, and installs only when asked, on the chosen channel", async () => {
    fake.setUpdate({ version: "0.2.0", notes: "Faster builds." });
    await open();
    const card = $("[data-updates=available]")!;
    expect(card.textContent).toContain("VELTRIX 0.2.0 is available");
    expect(card.textContent).toContain("Faster builds.");
    expect(fake.calls.some((c) => c.method === "update_install")).toBe(false);
    $("[data-updates=install]")!.click();
    await flushPromises();
    expect(fake.calls.find((c) => c.method === "update_install")?.input).toEqual({ channel: "stable" });
  });

  it("explains a failed install", async () => {
    fake.setUpdate({ version: "0.2.0" }, { fails: true });
    await open();
    $("[data-updates=install]")!.click();
    await flushPromises();
    expect($("[data-error]")?.textContent).toContain("The update couldn't be installed");
  });

  it("saves the channel and checks it again", async () => {
    await open();
    $("#channel-beta")!.click();
    await flushPromises();
    expect(fake.calls.filter((c) => c.method === "settings.set").at(-1)?.input).toEqual({ values: { update_channel: "beta" } });
    expect(checks().at(-1)?.input).toEqual({ channel: "beta" });
  });

  it("turns checking off", async () => {
    await open();
    $("[data-setting=updates_enabled]")!.click();
    await flushPromises();
    expect(fake.calls.filter((c) => c.method === "settings.set").at(-1)?.input).toEqual({ values: { updates_enabled: false } });
  });
});

describe("the catalogue (E12-02)", () => {
  const head = (expires_at: string) => ({
    head: {
      version: "2026.12.1",
      sequence: 4,
      published_at: "2026-12-09T10:00:00.000Z",
      expires_at,
      expired: expires_at < "2026-12-10",
      source: "baseline",
    },
  });

  it("says when no catalogue is installed yet", async () => {
    await open();
    expect($("[data-catalogue=none]")?.textContent).toContain("No catalogue is installed yet");
  });

  it("shows the head's version and until when it's up to date", async () => {
    fake.answers["catalogue.get"] = () => head("2027-03-09T10:00:00.000Z");
    await open();
    const box = $("[data-catalogue=head]")!;
    expect(box.textContent).toContain("Version 2026.12.1");
    expect(box.textContent).toContain("Up to date until");
    expect(box.querySelector("[data-status]")).toBeNull();
  });

  it("warns when the head is out of date", async () => {
    fake.answers["catalogue.get"] = () => head("2026-01-01T00:00:00.000Z");
    await open();
    const box = $("[data-catalogue=head]")!;
    expect(box.querySelector("[data-status=warning]")?.textContent).toContain("Out of date");
    expect(box.textContent).toContain("Everything keeps working");
  });
});
