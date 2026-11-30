import { flushPromises, mount } from "@vue/test-utils";
import { describe, expect, it } from "vitest";
import App from "../App.vue";

describe("App", () => {
  it("renders the product name", () => {
    expect(mount(App).text()).toContain("VELTRIX");
  });

  // html() pretty-prints through js-beautify; keeps the glob/minimatch overrides honest.
  it("renders formatted markup", () => {
    expect(mount(App).html()).toContain("<h1>VELTRIX</h1>");
  });
});

describe("App outside the desktop app", () => {
  it("says the engine needs the desktop app", async () => {
    const w = mount(App);
    await flushPromises();
    expect(w.text()).toContain("Open VELTRIX as the desktop app");
  });
});
