// The guided discovery review (UX S-05, W-2; Discovery Spec §15; E17-01, owner decisions
// 2026-12-10): the rules, and the screen from analysing to saved answers.
import { flushPromises, mount } from "@vue/test-utils";
import axe from "axe-core";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory, type Router } from "vue-router";
import { groupOf, groups, question, summary, words, type Profile } from "../lib/discovery";
import { createFakeEngine, sampleProfile, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));
const toasts = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
vi.mock("vue-sonner", async (real) => ({ ...(await real<object>()), toast: Object.assign(vi.fn(), toasts) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");

const mounted: { unmount(): void }[] = [];
const MINE = "0190f6a0-0000-7000-8000-00000000ws01";
let router: Router;

beforeEach(() => {
  fake = createFakeEngine();
  toasts.success.mockReset();
  toasts.error.mockReset();
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

function project(path: string): string {
  const r = fake.answers["project.add"]!({ path, workspace_id: MINE } as never) as { project: { project_id: string } };
  return r.project.project_id;
}

async function settled() {
  await flushPromises();
  await vi.dynamicImportSettled();
  await flushPromises();
}

async function open(path: string) {
  router = createAppRouter(createMemoryHistory());
  await router.push(path);
  await router.isReady();
  const w = mount(App, { global: { plugins: [createPinia(), router] }, attachTo: document.body });
  mounted.push(w);
  await flushPromises();
  fake.connect();
  await settle();
  await settled();
}

const $ = <T extends HTMLElement = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const text = (sel: string) => $(sel)?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const button = (label: string) =>
  [...document.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent?.trim() === label)!;

describe("the rules", () => {
  const p = sampleProfile() as unknown as Profile;

  it("groups the questions in a fixed order, leaving out empty groups", () => {
    expect(groupOf("services.primary_database")).toBe("database");
    expect(groupOf("processes.workers")).toBe("background");
    expect(groupOf("processes.release_tasks")).toBe("migrations");
    expect(groupOf("processes.web")).toBe("start");
    expect(groupOf("project.root")).toBe("which_app");
    expect(groupOf("env.secrets")).toBe("settings");
    expect(groupOf("php_extensions")).toBe("image");
    expect(groupOf("package_managers.node")).toBe("your_app");
    expect(groups(p).map((g) => g.group)).toEqual(["your_app", "database", "background", "settings"]);
  });

  it("asks a choice when there are candidates, else keep or skip", () => {
    const db = question("services.primary_database", p.fields["services.primary_database"]!);
    expect(db.kind).toBe("choose");
    expect(db.choices.map((c) => c.label)).toEqual(["mysql", "sqlite"]);
    expect(db.choices[0]!.evidence).toEqual([{ file: ".env.example", line: 23 }]);
    const php = question("runtime.php.selected", p.fields["runtime.php.selected"]!);
    expect(php.choices.map((c) => c.label)).toEqual(["8.4", "8.3"]);
    const workers = question("processes.workers", p.fields["processes.workers"]!);
    expect(workers.kind).toBe("keep");
    expect(workers.choices).toEqual([]);
  });

  it("says values in words and sums up the stack", () => {
    expect(words([{ name: "queue", command: ["php", "artisan", "queue:work"] }])).toBe("queue (php artisan queue:work)");
    expect(words(["APP_KEY", "DB_PASSWORD"])).toBe("APP_KEY, DB_PASSWORD");
    expect(words({ port: 8080, path: "/up" })).toBe("port: 8080, path: /up");
    expect(words(null)).toBe("");
    expect(summary(p)).toEqual(["laravel 12.74.0", "PHP 8.4", "npm", "vite", "pest"]);
  });
});

describe("the review", () => {
  it("analyses, asks each group with its evidence, and saves the answers", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/discovery`);
    expect(text("[data-section=not-run]")).toContain("This project hasn't been analysed");
    button("Analyse").click();
    await settled();

    expect(text("[data-section=summary]")).toContain("laravel 12.74.0 · PHP 8.4 · npm · vite · pest");
    // Your app: the PHP version, proposed 8.4.
    expect($("[data-group]")!.dataset.group).toBe("your_app");
    expect(text("[data-group]")).toContain("Step 1 of 4");
    expect(text("[data-field='runtime.php.selected']")).toContain("Which PHP version should it run on?");
    button("Continue").click();
    await flushPromises();

    // Database: a choice between the two the files suggest, each with its evidence.
    const db = $("[data-field='services.primary_database']")!;
    expect(db.textContent).toContain("Which database does this app use in production?");
    expect(db.textContent).toContain(".env.example:23");
    expect(db.textContent).toContain("config/database.php:19");
    expect(button("Back").disabled).toBe(false);
    db.querySelectorAll<HTMLButtonElement>("[role=radio]")[1]!.click();
    await flushPromises();
    button("Continue").click();
    await flushPromises();

    // Background work: kept as proposed.
    expect(text("[data-field='processes.workers'] [data-proposed]")).toBe("queue (php artisan queue:work --tries=3)");
    button("Continue").click();
    await flushPromises();

    // Settings and secrets: not needed.
    const secrets = $("[data-field='env.secrets']")!;
    [...secrets.querySelectorAll<HTMLElement>("label")].find((l) => l.textContent === "Not needed")!.click();
    await flushPromises();
    expect(button("Save answers")).toBeTruthy();
    button("Save answers").click();
    await settled();

    expect(fake.savedAnswers[id]).toEqual({
      "runtime.php.selected": "8.4",
      "services.primary_database": "sqlite",
      "processes.workers": [{ name: "queue", command: ["php", "artisan", "queue:work", "--tries=3"], count: 1 }],
      "env.secrets": null,
    });
    expect(toasts.success).toHaveBeenCalledWith("Answers saved");
    expect(router.currentRoute.value.name).toBe("project");
  });

  it("has nothing to ask when everything was found", async () => {
    const id = project("/work/shop");
    const p = sampleProfile();
    p.requires_confirmation = [];
    fake.profiles[id] = p;
    await open(`/projects/${id}/discovery`);
    expect(text("[data-section=nothing]")).toContain("there's nothing to ask");
    expect(document.querySelector("[data-group]")).toBeNull();
  });

  it("has no accessibility violations", async () => {
    const id = project("/work/shop");
    fake.profiles[id] = sampleProfile();
    await open(`/projects/${id}/discovery`);
    button("Continue").click();
    await flushPromises();
    const r = await axe.run(document.body, { rules: { region: { enabled: false } } });
    expect(r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(" ")}`)).toEqual([]);
  });
});
