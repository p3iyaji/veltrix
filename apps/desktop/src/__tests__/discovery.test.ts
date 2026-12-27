// The guided discovery review (UX S-05, W-2; Discovery Spec §15; E17-01, owner decisions
// 2026-12-10): the rules, and the screen from analysing to saved answers.
import { flushPromises, mount } from "@vue/test-utils";
import axe from "axe-core";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory, type Router } from "vue-router";
import {
  advancedAnswers,
  editorFor,
  groupOf,
  groups,
  parseEdit,
  question,
  selectOptions,
  summary,
  unanswered,
  words,
  type Profile,
} from "../lib/discovery";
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
    expect(router.currentRoute.value.name).toBe("files-review");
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

describe("the advanced table's rules (E17-02)", () => {
  const p = sampleProfile() as unknown as Profile;

  it("picks an editor by type and lists a select's options once each", () => {
    expect(editorFor("services.primary_database", p.fields["services.primary_database"]!)).toBe("select");
    expect(editorFor("processes.workers", p.fields["processes.workers"]!)).toBe("json");
    expect(editorFor("framework", p.fields.framework!)).toBe("select");
    expect(editorFor("tests.framework", p.fields["tests.framework"]!)).toBe("text");
    expect(selectOptions("services.primary_database", p.fields["services.primary_database"]!).map((o) => o.label))
      .toEqual(["mysql", "sqlite", "mariadb", "pgsql"]);
  });

  it("parses edits, refusing what isn't valid", () => {
    expect(parseEdit("json", "[1, 2]")).toEqual({ value: [1, 2] });
    expect(parseEdit("json", "[1,")).toEqual({ error: "json" });
    expect(parseEdit("number", "3001")).toEqual({ value: 3001 });
    expect(parseEdit("number", "x")).toEqual({ error: "number" });
    expect(parseEdit("text", "  ")).toEqual({ value: null });
  });

  it("needs a choice where the files suggest some, and saves edits with the asked fields", () => {
    expect(unanswered(p, {})).toEqual(["services.primary_database"]);
    expect(unanswered(p, { "services.primary_database": "mysql" })).toEqual([]);
    const a = advancedAnswers(p, { "services.primary_database": "mysql", "tests.framework": "phpunit" });
    expect(Object.keys(a).sort()).toEqual(
      ["env.secrets", "processes.workers", "runtime.php.selected", "services.primary_database", "tests.framework"],
    );
    expect(a["runtime.php.selected"]).toBe("8.4");
  });
});

describe("the advanced review", () => {
  it("shows every field, explains it, edits it and saves", async () => {
    fake.settings.mode = "advanced";
    const id = project("/work/shop");
    fake.profiles[id] = sampleProfile();
    await open(`/projects/${id}/discovery`);

    const rows = [...document.querySelectorAll<HTMLElement>("[data-row]")].map((r) => r.dataset.row);
    expect(rows).toEqual([...rows].sort());
    expect(rows).toContain("framework");
    expect(document.querySelector("[data-group]")).toBeNull();
    // The database needs an answer: saving waits for it.
    expect($("[data-row='services.primary_database'] [data-flag=missing]")).not.toBeNull();
    expect(text("[data-section=missing]")).toContain("services.primary_database");
    expect(button("Save answers").disabled).toBe(true);

    // Why? shows the evidence, the rule, the candidates and the reasons.
    $<HTMLButtonElement>("[aria-label='Why services.primary_database?']")!.click();
    await flushPromises();
    const why = text("[data-why='services.primary_database']");
    expect(why).toContain(".env.example:23");
    expect(why).toContain("read by laravel.services@1.1.0");
    expect(why).toContain("the files disagree about the database");

    // Pick the database.
    $<HTMLButtonElement>("[aria-label='Edit services.primary_database']")!.click();
    await flushPromises();
    const select = $<HTMLSelectElement>("[data-editor='services.primary_database'] select")!;
    select.value = "0";
    select.dispatchEvent(new Event("change"));
    button("Apply").click();
    await flushPromises();
    expect(text("[data-row='services.primary_database'] [data-value]")).toBe("mysql");
    expect($("[data-row='services.primary_database'] [data-flag=edited]")).not.toBeNull();
    expect(button("Save answers").disabled).toBe(false);

    // Edit the workers as JSON: bad JSON is refused, good JSON applied.
    $<HTMLButtonElement>("[aria-label='Edit processes.workers']")!.click();
    await flushPromises();
    const box = $<HTMLTextAreaElement>("[data-editor='processes.workers'] textarea")!;
    box.value = "[{";
    box.dispatchEvent(new Event("input"));
    button("Apply").click();
    await flushPromises();
    expect(text("[data-editor='processes.workers'] [role=alert]")).toBe("That isn't valid JSON.");
    box.value = '[{"name":"mail","command":["php","artisan","queue:work","--queue=mail"],"count":2}]';
    box.dispatchEvent(new Event("input"));
    button("Apply").click();
    await flushPromises();

    button("Save answers").click();
    await settled();
    expect(fake.savedAnswers[id]).toEqual({
      "services.primary_database": "mysql",
      "processes.workers": [{ name: "mail", command: ["php", "artisan", "queue:work", "--queue=mail"], count: 2 }],
      "env.secrets": ["APP_KEY", "DB_PASSWORD"],
      "runtime.php.selected": "8.4",
    });
    expect(router.currentRoute.value.name).toBe("files-review");
  });

  it("has no accessibility violations", async () => {
    fake.settings.mode = "advanced";
    const id = project("/work/shop");
    fake.profiles[id] = sampleProfile();
    await open(`/projects/${id}/discovery`);
    $<HTMLButtonElement>("[aria-label='Why services.primary_database?']")!.click();
    $<HTMLButtonElement>("[aria-label='Edit processes.workers']")!.click();
    await flushPromises();
    const r = await axe.run(document.body, { rules: { region: { enabled: false } } });
    expect(r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(" ")}`)).toEqual([]);
  });
});

describe("the files review (E17-03)", () => {
  function answeredProject() {
    const id = project("/work/shop");
    const p = sampleProfile();
    p.requires_confirmation = [];
    fake.profiles[id] = p;
    return id;
  }

  it("is the next action once the answers are saved", async () => {
    const id = answeredProject();
    await open(`/projects/${id}`);
    expect(text("[data-section=next]")).toContain("Write your project's files");
    button("Review files…").click();
    await settled();
    expect(router.currentRoute.value.name).toBe("files-review");
  });

  it("shows what will be written, what waits and what's left alone, then writes", async () => {
    const id = answeredProject();
    await open(`/projects/${id}/files`);
    expect(text("[data-section=writes]")).toContain(".veltrix/project.json");
    expect(text("[data-file='.veltrix/project.json']")).toContain("+{}");
    expect(text("[data-section=waiting]")).toContain(".veltrix/dependencies.json: needs the catalogue");
    expect(text("[data-section=left-alone]")).toContain("Dockerfile: Dockerfile is your own file");
    expect(text("[data-section=unchanged]")).toBe("1 file(s) already up to date.");

    // Untick the code change, then confirm.
    const box = $<HTMLInputElement>("[data-change='laravel.trust_proxies']")!;
    expect(box.checked).toBe(true);
    box.click();
    await flushPromises();
    button("Confirm and write").click();
    await settled();
    const call = fake.applied[id]![0]!;
    expect(call.skip_changes).toEqual(["laravel.trust_proxies"]);
    expect(call.key).toMatch(/^[0-9a-f-]{36}$/);
    expect(toasts.success).toHaveBeenCalledWith("1 file(s) written");
    // The commit offer (E17-04); "Not now" goes back to the project.
    expect(text("[data-section=commit]")).toContain("Commit these changes?");
    button("Not now").click();
    await settled();
    expect(fake.commits[id]).toBeUndefined();
    expect(router.currentRoute.value.name).toBe("project");
    expect(text("[data-section=next]")).not.toContain("Write your project's files");
  });

  it("offers to analyse again when something must be fixed first", async () => {
    const id = answeredProject();
    fake.previewFindings[id] = ["choose the php version (runtime.php.selected)"];
    await open(`/projects/${id}/files`);
    expect(text("[data-section=findings]")).toContain("choose the php version");
    expect(text("[data-section=findings]")).toContain("uses the installed catalogue");
    $<HTMLButtonElement>("[data-action=reanalyse]")!.click();
    await settled();
    expect(fake.analysed).toEqual([id]);
    expect(router.currentRoute.value.name).toBe("discovery-review");
  });

  it("doesn't offer to analyse again when nothing needs fixing", async () => {
    const id = answeredProject();
    await open(`/projects/${id}/files`);
    expect($("[data-action=reanalyse]")).toBeNull();
  });
});

describe("the commit offer (E17-04)", () => {
  function answeredProject() {
    const id = project("/work/shop");
    const p = sampleProfile();
    p.requires_confirmation = [];
    fake.profiles[id] = p;
    return id;
  }

  async function write(id: string) {
    await open(`/projects/${id}/files`);
    button("Confirm and write").click();
    await settled();
  }

  it("commits only the files just written, with the edited message", async () => {
    const id = answeredProject();
    await write(id);
    const shown = [...document.querySelectorAll("[data-section=commit] li")].map((li) => li.textContent?.trim());
    expect(shown).toContain(".veltrix/project.json");
    const box = $<HTMLTextAreaElement>("#files-commit-message")!;
    expect(box.value).toBe("Add VELTRIX configuration");
    box.value = "Add VELTRIX files";
    box.dispatchEvent(new Event("input"));
    await flushPromises();
    button("Commit").click();
    await settled();
    const call = fake.commits[id]![0]!;
    expect(call.message).toBe("Add VELTRIX files");
    expect(call.paths).toContain(".veltrix/project.json");
    expect(call.paths).toEqual(shown);
    expect(call.key).toMatch(/^[0-9a-f-]{36}$/);
    expect(toasts.success).toHaveBeenCalledWith("Committed 0123456");
    expect(router.currentRoute.value.name).toBe("project");
  });

  it("can't commit an empty message", async () => {
    const id = answeredProject();
    await write(id);
    const box = $<HTMLTextAreaElement>("#files-commit-message")!;
    box.value = "   ";
    box.dispatchEvent(new Event("input"));
    await flushPromises();
    expect(button("Commit").disabled).toBe(true);
  });

  it("explains a failed commit and stays on the offer", async () => {
    const id = answeredProject();
    fake.commitFails[id] = "GIT_IDENTITY_MISSING";
    await write(id);
    button("Commit").click();
    await settled();
    expect(router.currentRoute.value.name).toBe("files-review");
    expect(text("[data-section=commit]")).toContain("Git doesn't know who you are");
  });

  it("explains instead of committing in an untrusted repository", async () => {
    const id = answeredProject();
    fake.commitOffer[id] = "untrusted";
    await write(id);
    expect(text("[data-section=commit-not-offered]")).toContain("Git settings aren't trusted");
    expect($("#files-commit-message")).toBeNull();
    button("Done").click();
    await settled();
    expect(fake.commits[id]).toBeUndefined();
    expect(router.currentRoute.value.name).toBe("project");
  });

  it("has no accessibility violations", async () => {
    const id = answeredProject();
    await write(id);
    const r = await axe.run(document.body, { rules: { region: { enabled: false } } });
    expect(r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(" ")}`)).toEqual([]);
  });

  it("has no accessibility violations", async () => {
    const id = answeredProject();
    await open(`/projects/${id}/files`);
    const r = await axe.run(document.body, { rules: { region: { enabled: false } } });
    expect(r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(" ")}`)).toEqual([]);
  });
});
