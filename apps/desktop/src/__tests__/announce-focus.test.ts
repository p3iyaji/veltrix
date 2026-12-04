// Live-region announcements and focus management (UX §13.1; E09-08).
import { flushPromises, mount } from "@vue/test-utils";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory } from "vue-router";
import { THROTTLE_MS, announce, forget, regions, resetAnnouncer } from "@/lib/announcer";
import { focusHeading } from "@/lib/focus";
import { createFakeEngine, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");

describe("announce", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    resetAnnouncer();
  });
  afterEach(() => vi.useRealTimers());

  it("says a keyed message at most every 2 s, keeping only the latest", () => {
    announce("Building", { key: "job:1" });
    expect(regions.polite.text).toBe("Building");
    announce("Testing", { key: "job:1" });
    announce("Packaging", { key: "job:1" });
    expect(regions.polite.text).toBe("Building");
    vi.advanceTimersByTime(THROTTLE_MS - 1);
    expect(regions.polite.text).toBe("Building");
    vi.advanceTimersByTime(1);
    expect(regions.polite.text).toBe("Packaging");
  });

  it("throttles each key on its own", () => {
    announce("Job one running", { key: "job:1" });
    announce("Job two running", { key: "job:2" });
    expect(regions.polite.text).toBe("Job two running");
  });

  it("says errors at once, assertively", () => {
    announce("Building", { key: "job:1" });
    announce("The build failed", { politeness: "assertive" });
    expect(regions.assertive.text).toBe("The build failed");
  });

  it("says a repeat again, and drops what waits for a forgotten key", () => {
    announce("Engine ready");
    const first = regions.polite.id;
    announce("Engine ready");
    expect(regions.polite.id).toBe(first + 1);

    announce("a", { key: "k" });
    announce("b", { key: "k" });
    forget("k");
    vi.advanceTimersByTime(THROTTLE_MS);
    expect(regions.polite.text).toBe("a");
  });
});

describe("focus", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  it("focuses a marked target, else the h1, else the container", () => {
    document.body.innerHTML = `<section id="a"><h1>Title</h1><h2 data-focus-target>Part</h2></section>
      <section id="b"><p>x</p><h1>Only</h1></section><section id="c"><p>none</p></section>`;
    expect(focusHeading(document.getElementById("a"))?.textContent).toBe("Part");
    const h1 = focusHeading(document.getElementById("b"))!;
    expect([h1.textContent, h1.getAttribute("tabindex"), document.activeElement]).toEqual(["Only", "-1", h1]);
    expect(focusHeading(document.getElementById("c"))?.id).toBe("c");
  });

  describe("in the app", () => {
    const mounted: { unmount(): void }[] = [];
    beforeEach(() => {
      fake = createFakeEngine();
      resetAnnouncer();
    });
    afterEach(() => {
      for (const w of mounted.splice(0)) w.unmount();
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
      return router;
    }

    async function go(router: Awaited<ReturnType<typeof open>>, path: string) {
      await router.push(path);
      await vi.dynamicImportSettled();
      await flushPromises();
    }

    it("moves focus to the new screen's heading, not on the first one", async () => {
      const router = await open("/");
      expect(document.activeElement).toBe(document.body);
      await go(router, "/servers");
      expect(document.activeElement?.tagName).toBe("H1");
      expect(document.activeElement?.textContent?.trim()).toBe("Servers");
      await go(router, "/settings/general");
      expect(document.activeElement?.textContent?.trim()).toBe("Settings");
    });

    it("moves focus to the section's heading between Settings sections", async () => {
      const router = await open("/settings/general");
      await go(router, "/settings/privacy");
      expect(document.activeElement?.id).toBe("section-title");
      expect(document.activeElement?.textContent?.trim()).toBe("Privacy");
    });

    it("has one polite and one assertive region, and announces the engine's state", async () => {
      await open("/");
      // The app's two regions; the toaster keeps its own for toasts.
      expect(document.querySelectorAll("[data-live]")).toHaveLength(2);
      expect(document.querySelectorAll("main [aria-live]")).toHaveLength(0);
      expect(document.querySelector("[data-live=polite]")?.textContent?.trim()).toBe("Engine ready");
    });
  });
});
