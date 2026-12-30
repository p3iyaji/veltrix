// The graph is loaded when first shown; a failed load is retried, then replaced by a message
// rather than an empty box.
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";
import { h } from "vue";
import { createI18n } from "vue-i18n";
import { GRAPH_RETRIES, lazyGraphView } from "@/components/pipeline/lazyGraph";
import en from "../i18n/locales/en.json";


function i18n() {
  return createI18n({ legacy: false, locale: "en", messages: { en } });
}

async function shown(failing: number) {
  let failures = failing;
  const Graph = lazyGraphView(async () => {
    if (failures > 0) {
      failures -= 1;
      throw new TypeError("Importing a module script failed.");
    }
    return { render: () => h("div", { "data-view": "graph" }) };
  });
  const w = mount({ render: () => h(Graph) }, { global: { plugins: [i18n()] } });
  for (let i = 0; i < 10; i += 1) {
    await flushPromises();
    await vi.advanceTimersByTimeAsync(1000);
  }
  return w;
}

describe("the graph, loaded when first shown", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows after a load that failed and was tried again", async () => {
    vi.useFakeTimers();
    const w = await shown(GRAPH_RETRIES);
    expect(w.find("[data-view=graph]").exists()).toBe(true);
    expect(w.find("[data-graph-unavailable]").exists()).toBe(false);
  });

  it("says so, instead of an empty box, when it can't be loaded", async () => {
    vi.useFakeTimers();
    const w = await shown(GRAPH_RETRIES + 1);
    expect(w.find("[data-view=graph]").exists()).toBe(false);
    expect(w.find("[data-graph-unavailable]").text()).toContain("The graph couldn't be loaded");
  });
});
