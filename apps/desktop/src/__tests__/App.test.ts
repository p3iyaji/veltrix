import { flushPromises, mount } from "@vue/test-utils";
import { createPinia } from "pinia";
import { describe, expect, it } from "vitest";
import { createMemoryHistory } from "vue-router";
import App from "../App.vue";
import { createAppRouter } from "../router";

async function mountApp(path = "/") {
  const router = createAppRouter(createMemoryHistory());
  await router.push(path);
  await router.isReady();
  const w = mount(App, { global: { plugins: [createPinia(), router] } });
  await flushPromises();
  return { w, router };
}

describe("App", () => {
  it("renders the product name on the home route", async () => {
    const { w } = await mountApp();
    expect(w.text()).toContain("VELTRIX");
  });

  // html() pretty-prints through js-beautify; keeps the glob/minimatch overrides honest.
  it("renders formatted markup", async () => {
    const { w } = await mountApp();
    expect(w.html()).toContain("<h1>VELTRIX</h1>");
  });

  it("sends unknown routes home", async () => {
    const { router } = await mountApp("/no/such/screen");
    expect(router.currentRoute.value.name).toBe("home");
  });
});

describe("App outside the desktop app", () => {
  it("says the engine needs the desktop app", async () => {
    const { w } = await mountApp();
    expect(w.text()).toContain("Open VELTRIX as the desktop app");
  });
});
