// Accessibility checks for every component story (E09-03): axe-core finds no violations.
// Colour contrast is checked against the tokens in tokens.test.ts; jsdom can't compute it.
import { mount } from "@vue/test-utils";
import axe from "axe-core";
import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { defineComponent, h } from "vue";
import { TooltipProvider } from "@/components/ui/tooltip";
import { stories } from "@/views/stories";

vi.mock("@/ipc", () => ({ engine: { openExternal: vi.fn(async () => true) } }));

async function violations(component: object) {
  const wrapper = mount(
    defineComponent({ render: () => h("main", [h(TooltipProvider, () => h(component))]) }),
    { attachTo: document.body },
  );
  const result = await axe.run(wrapper.element as Element, {
    rules: { "color-contrast": { enabled: false } },
  });
  wrapper.unmount();
  return result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(" | ")}`);
}

beforeEach(() => {
  // Components read the mode from the settings store (E09-07).
  setActivePinia(createPinia());
});

afterEach(() => {
  document.body.innerHTML = "";
});

describe("component stories", () => {
  it("cover the VELTRIX components", () => {
    expect(stories.map((s) => s.name)).toEqual(
      expect.arrayContaining([
        "ConfirmBar",
        "EvidenceLink",
        "ExplainPanel",
        "NextActionCard",
        "StatusBadge",
        "StepTimeline",
        "GuidedTerm",
      ]),
    );
  });

  it.each(stories.map((s) => [s.name, s.component] as const))("%s has no axe violations", async (_, component) => {
    expect(await violations(component)).toEqual([]);
  });

  it("would catch a violation", async () => {
    const broken = defineComponent({ render: () => h("button", { type: "button" }) });
    expect((await violations(broken)).join()).toContain("button-name");
  });
});
