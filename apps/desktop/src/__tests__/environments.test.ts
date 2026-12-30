// Environments (UX S-11, S-12; E27-01, E27-03, owner decisions 2026-12-29): the cards with the
// server each target means here, adding an environment and its pipeline stages, and the detail
// tabs editing one draft: binding the target natively, domains, policies at their kind's
// defaults, saving with the drift check, and the commit offer.
import { EngineError } from "@veltrix/ipc-client";
import { flushPromises, mount } from "@vue/test-utils";
import axe from "axe-core";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory, type Router } from "vue-router";
import { createFakeEngine, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));
const toasts = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
vi.mock("vue-sonner", async (real) => ({ ...(await real<object>()), toast: Object.assign(vi.fn(), toasts) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");
const { draftFor, forgetDrafts } = await import("../components/pipeline/model");

const mounted: { unmount(): void }[] = [];
const MINE = "0190f6a0-0000-7000-8000-00000000ws01";
const WEB1 = "0190f6a0-0000-7000-8000-00000000web1";
const WEB2 = "0190f6a0-0000-7000-8000-00000000web2";
let router: Router;

const engineError = (code: string) =>
  new EngineError({ code: -32000, message: code, data: { code, message: code, retryable: false, explanation_id: "x" } } as never);

const SERVERS = [
  { server_id: WEB1, label: "web-1", host: "203.0.113.10", port: 22, login_user: "root", expected_fingerprint: null, os_id: "ubuntu", os_version: "24.04", arch: "x86_64", created_at: "t", host_key: null, key: null },
  { server_id: WEB2, label: "web-2", host: "203.0.113.11", port: 22, login_user: "root", expected_fingerprint: null, os_id: "ubuntu", os_version: "24.04", arch: "x86_64", created_at: "t", host_key: null, key: null },
];
const STAGING = {
  schema_version: 1, name: "staging", kind: "staging", target: "web-1", deploy: { method: "compose" },
  domains: [{ host: "staging.example.com", primary: true }],
};
const DEFAULTS = {
  require_approval: false, approval_expires: "24h", tests_not_run: "warn", tests_failed: "block", vulnerabilities: { block_at: "never" },
  audit_not_run: "warn", missing_secrets: "block", key_drift: "warn", destructive_migrations: "require_approval_and_backup",
  unknown_risk_migrations: "warn", unpinned_images: "warn", downtime_restart: "warn", backup_before_migrations: false,
};
const PIPELINE = {
  schema_version: 1, name: "CI",
  stages: [
    { id: "install", type: "dependency_install" },
    { id: "build", type: "image_build", depends_on: ["install"] },
  ],
};

let file: Record<string, unknown>;
let server: Record<string, unknown> | null;

beforeEach(() => {
  fake = createFakeEngine();
  forgetDrafts();
  toasts.success.mockReset();
  toasts.error.mockReset();
  file = structuredClone(STAGING);
  server = { server_id: WEB1, label: "web-1", host: "203.0.113.10", how: "label", ready: false };
  fake.answers["server.list"] = () => ({ servers: SERVERS });
  fake.answers["environment.list"] = () => ({
    environments: [
      { name: "production", state: "present", kind: "production", target: "prod-box", local: false, domains: ["example.com"], errors: 1, server: null, reason: null },
      { name: "staging", state: "present", kind: "staging", target: "web-1", local: false, domains: ["staging.example.com"], errors: 0, server, reason: null },
    ],
  });
  fake.answers["environment.get"] = () => ({ state: "present", environment: structuredClone(file), findings: [], defaults: DEFAULTS, server });
  fake.answers["environment.validate"] = () => ({ valid: true, findings: [] });
  fake.answers["environment.save"] = (input: { environment: Record<string, unknown> }) => {
    file = structuredClone(input.environment);
    return { written: [".veltrix/environments/staging.json"], config_hash: "h", approved_changes: 0 };
  };
  fake.answers["environment.target.bind"] = (input: { target: string; server_id?: string }) => {
    server = input.server_id
      ? { server_id: WEB2, label: "web-2", host: "203.0.113.11", how: "bound", ready: null }
      : { server_id: WEB1, label: "web-1", host: "203.0.113.10", how: "label", ready: false };
    return { target: input.target, server };
  };
  fake.answers["pipeline.get"] = () => ({ state: "present", pipeline: structuredClone(PIPELINE), layout: null, layout_note: null, findings: [] });
  fake.answers["pipeline.validate"] = () => ({ valid: true, findings: [] });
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
const text = (sel: string) => $(sel)?.textContent?.replace(/\s+/g, " ").trim();
const calls = (method: string) => fake.calls.filter((c) => c.method === method);
const click = async (sel: string) => {
  $<HTMLButtonElement>(sel)!.click();
  await settled();
};
const pick = async (sel: string, value: string) => {
  const el = $<HTMLSelectElement>(sel)!;
  el.value = value;
  el.dispatchEvent(new Event("change"));
  await settled();
};
const type = async (sel: string, value: string) => {
  const el = $<HTMLInputElement>(sel)!;
  el.value = value;
  el.dispatchEvent(new Event("input"));
  await settled();
};
const cells = (sel: string) => [...document.querySelectorAll(`${sel} td`)].map((c) => c.textContent?.replace(/\s+/g, " ").trim());
const axeClean = async () => {
  const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
  expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
};

describe("Environments", () => {
  it("is a project tab with a card per environment and the server its target means here", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}`);
    await click("[data-tab=project-environments]");
    expect(router.currentRoute.value.name).toBe("project-environments");
    expect(text("[data-environment=production] [data-server]")).toBe("No server called “prod-box” on this computer.");
    expect(text("[data-environment=production] [data-errors]")).toBe("1 problem in the file");
    expect(text("[data-environment=staging] [data-server]")).toBe("Deploys to web-1 (203.0.113.10). · server not prepared yet");
    expect(text("[data-environment=staging] [data-domains]")).toBe("staging.example.com");
    expect(calls("environment.list").at(-1)?.meta).toMatchObject({ project_id: id });
    await axeClean();
  });

  it("adds an environment, then its deployment stages to the pipeline draft and a commit", async () => {
    const id = project("/work/shop");
    fake.answers["environment.list"] = () => ({ environments: [] });
    await open(`/projects/${id}/environments`);
    expect($("[data-empty=environments]")).not.toBeNull();
    await click("[data-action=add-environment]");
    // Staging first, named after its kind, on the first registered server.
    expect($<HTMLSelectElement>("select[name=kind]")!.value).toBe("staging");
    expect($<HTMLInputElement>("input[name=name]")!.value).toBe("staging");
    expect($<HTMLSelectElement>("select[name=target]")!.value).toBe("web-1");
    await axeClean();
    await click("[data-action=save-environment]");
    expect(calls("environment.save").at(-1)!.input).toEqual({
      name: "staging",
      environment: { schema_version: 1, name: "staging", kind: "staging", target: "web-1", deploy: { method: "compose" } },
      base: null,
    });
    expect(text("[data-section=added]")).toContain("staging is added.");

    await click("[data-action=commit-environment]");
    expect(fake.commits[id]?.at(-1)).toMatchObject({ message: "Add the staging environment", paths: [".veltrix/environments/staging.json"] });

    await click("[data-action=add-stages]");
    expect(router.currentRoute.value.name).toBe("project-pipeline");
    const stages = draftFor(id).pipeline.value!.stages as Record<string, unknown>[];
    expect(stages.at(-1)).toEqual({ id: "staging", type: "deployment", depends_on: ["build"], environment: "staging" });
    expect(draftFor(id).dirty.value).toBe(true);
  });

  it("puts an approval before a production deployment, after staging's", async () => {
    const id = project("/work/shop");
    const m = draftFor(id);
    const { autoLayout } = await import("../components/pipeline/layout");
    m.load(PIPELINE, null, autoLayout);
    expect(m.addEnvironmentStages("staging", "staging")).toEqual(["staging"]);
    expect(m.addEnvironmentStages("production", "production")).toEqual(["approve-production", "production"]);
    const stages = m.pipeline.value!.stages as Record<string, unknown>[];
    expect(stages.slice(-2)).toEqual([
      { id: "approve-production", type: "manual_approval", depends_on: ["staging"] },
      { id: "production", type: "deployment", depends_on: ["approve-production"], environment: "production" },
    ]);
    // Already deployed: nothing more; one undo takes production's stages away together.
    expect(m.addEnvironmentStages("production", "production")).toBeNull();
    m.undo();
    expect((m.pipeline.value!.stages as unknown[]).length).toBe(3);
  });

  it("binds the target to another server, natively, and back to the server with its name", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/environments/staging`);
    expect(text("[data-status-server]")).toContain("Deploys to web-1 (203.0.113.10).");
    await click("[data-tab=server]");
    expect(text("[data-binding] p")).toBe("On this computer, it deploys to web-1 (203.0.113.10), the server with that name.");
    await pick("select[name=bind_to]", WEB2);
    await click("[data-action=bind]");
    expect(calls("environment.target.bind").at(-1)).toMatchObject({ input: { target: "web-1", server_id: WEB2 }, meta: { project_id: id } });
    expect(text("[data-binding] p")).toBe("On this computer, it deploys to web-2 (203.0.113.11), as bound here.");
    await click("[data-action=unbind]");
    expect(calls("environment.target.bind").at(-1)!.input).toEqual({ target: "web-1" });
    await axeClean();
  });

  it("edits domains and policies in one draft, checks it, saves it and offers a commit", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/environments/staging`);
    await click("[data-tab=server]");
    await type("input[name=domain]", "WWW.Example.com");
    await click("[data-action=add-domain]");
    expect($("[data-domain='www.example.com']")).not.toBeNull();

    await click("[data-tab=policies]");
    const select = "[data-policy=tests_failed] select";
    expect($<HTMLSelectElement>(select)!.value).toBe("default");
    expect($<HTMLSelectElement>(select)!.options[0]!.text.trim()).toBe("Default (Block)");
    await pick(select, "warn");
    await new Promise((r) => setTimeout(r, 350));
    await settled();
    expect(calls("environment.validate").at(-1)!.input).toMatchObject({ name: "staging" });
    await axeClean();

    await click("[data-action=save]");
    const saved = calls("environment.save").at(-1)!.input as { environment: Record<string, unknown>; base: unknown };
    expect(saved.base).toEqual(STAGING);
    expect(saved.environment.policies).toEqual({ tests_failed: "warn" });
    expect(saved.environment.domains).toEqual([
      { host: "staging.example.com", primary: true },
      { host: "www.example.com" },
    ]);
    expect($("[data-section=save]")).toBeNull();
    await click("[data-action=commit]");
    expect(fake.commits[id]?.at(-1)).toMatchObject({ message: "Update the staging environment", paths: [".veltrix/environments/staging.json"] });

    // Back to the default: the key leaves the file.
    await pick(select, "default");
    await click("[data-action=save]");
    const again = calls("environment.save").at(-1)!.input as { environment: Record<string, unknown> };
    expect(again.environment.policies).toBeUndefined();
  });

  it("refuses to save over a file changed on disk unless asked", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/environments/staging`);
    await click("[data-tab=policies]");
    await pick("[data-policy=require_approval] select", "true");
    fake.answers["environment.save"] = (input: { overwrite?: boolean }) => {
      if (!input.overwrite) throw engineError("VALIDATION_CONFIG_DRIFT");
      return { written: [".veltrix/environments/staging.json"], config_hash: "h", approved_changes: 1 };
    };
    await click("[data-action=save]");
    expect(text("[data-section=save] [role=alert]")).toContain("The file changed on disk");
    await click("[data-action=save]");
    expect(calls("environment.save").at(-1)!.input).toMatchObject({ overwrite: true });
  });

  it("edits variables and moves one that looks like a secret into the secrets", async () => {
    const id = project("/work/shop");
    file = { ...structuredClone(STAGING), variables: { APP_ENV: "staging", STRIPE_SECRET: "sk_live_x", WORKERS: 2 } };
    fake.answers["environment.get"] = () => ({
      state: "present", environment: structuredClone(file), defaults: DEFAULTS, server,
      findings: [{ file: ".veltrix/environments/staging.json", pointer: "/variables/STRIPE_SECRET", rule: "E014", severity: "warning", message: "STRIPE_SECRET looks like a secret.", explanation_id: "x" }],
    });
    fake.answers["secret.list"] = () => ({ secrets: [] });
    await open(`/projects/${id}/environments/staging`);
    await click("[data-tab=variables]");
    expect($("[data-variable=APP_ENV] [data-looks-secret]")).toBeNull();
    expect(text("[data-variable=STRIPE_SECRET] [data-looks-secret]")).toContain("looks like a secret");
    await type("[data-variable=WORKERS] input", "3");
    await click("[data-variable=STRIPE_SECRET] [data-action=move-to-secrets]");
    expect($("[data-variable=STRIPE_SECRET]")).toBeNull();
    // Declared but not saved yet: no value can be set until the file is saved.
    expect(text("[data-secret=STRIPE_SECRET] [data-secret-value]")).toBe("Save the file first; then its value can be set.");
    expect($("[data-secret=STRIPE_SECRET] [data-action=set-secret]")).toBeNull();
    await axeClean();
    await click("[data-action=save]");
    const saved = calls("environment.save").at(-1)!.input as { environment: Record<string, unknown> };
    expect(saved.environment.variables).toEqual({ APP_ENV: "staging", WORKERS: 3 });
    expect(saved.environment.secrets).toEqual([{ name: "STRIPE_SECRET" }]);
    expect(JSON.stringify(saved.environment)).not.toContain("sk_live_x");
  });

  it("sets a secret through a write-only field, replaces and deletes it, and shows values no longer declared", async () => {
    const id = project("/work/shop");
    file = { ...structuredClone(STAGING), secrets: [{ name: "DB_PASSWORD" }] };
    let stored: Record<string, unknown>[] = [{ name: "OLD_TOKEN", description: null, version: 2, created_at: "2026-12-01T10:00:00.000Z", updated_at: "2026-12-01T10:00:00.000Z" }];
    fake.answers["secret.list"] = () => ({ secrets: structuredClone(stored) });
    fake.answers["secret.set"] = (input: { name: string }) => {
      stored = [...stored.filter((x) => x.name !== input.name), { name: input.name, description: null, version: 1, created_at: "2026-12-29T10:00:00.000Z", updated_at: "2026-12-29T10:00:00.000Z" }];
      return { name: input.name, version: 1, replaced: false };
    };
    fake.answers["secret.delete"] = (input: { name: string }) => {
      stored = stored.filter((x) => x.name !== input.name);
      return { name: input.name, deleted: true };
    };
    await open(`/projects/${id}/environments/staging`);
    await click("[data-tab=variables]");
    expect(text("[data-secret=DB_PASSWORD] [data-secret-value]")).toBe("No value yet.");
    expect(text("[data-undeclared=OLD_TOKEN]")).toContain("the file no longer declares this name");
    expect(calls("secret.list").at(-1)!.input).toEqual({ scope: "environment", environment: "staging" });

    await click("[data-secret=DB_PASSWORD] [data-action=set-secret]");
    const field = $<HTMLInputElement>("[data-secret=DB_PASSWORD] input[name=secret_value]")!;
    expect(field.type).toBe("password");
    expect(document.activeElement).toBe(field);
    await type("[data-secret=DB_PASSWORD] input[name=secret_value]", "hunter2-correct");
    await click("[data-secret=DB_PASSWORD] [data-action=save-secret]");
    expect(calls("secret.set").at(-1)).toMatchObject({
      input: { scope: "environment", environment: "staging", name: "DB_PASSWORD", value: "hunter2-correct" },
      meta: { project_id: id },
    });
    // Gone from the page: no field, no value anywhere in the DOM.
    expect($("[data-secret=DB_PASSWORD] input[name=secret_value]")).toBeNull();
    expect(document.body.innerHTML).not.toContain("hunter2-correct");
    expect(text("[data-secret=DB_PASSWORD] [data-secret-value]")).toMatch(/^Value set \(version 1, .+\)\.$/);
    await axeClean();

    // Declined in the native dialog: nothing changes, and the value still leaves the page.
    fake.answers["secret.set"] = () => {
      throw engineError("CONFIRM_DECLINED");
    };
    await click("[data-secret=DB_PASSWORD] [data-action=set-secret]");
    await type("[data-secret=DB_PASSWORD] input[name=secret_value]", "another-one");
    await click("[data-secret=DB_PASSWORD] [data-action=save-secret]");
    expect($<HTMLInputElement>("[data-secret=DB_PASSWORD] input[name=secret_value]")!.value).toBe("");
    expect(document.body.innerHTML).not.toContain("another-one");
    await click("[data-secret=DB_PASSWORD] [data-action=cancel-secret]");

    // Deleting the undeclared value asks inline first.
    await click("[data-undeclared=OLD_TOKEN] [data-action=delete-secret]");
    expect(calls("secret.delete")).toHaveLength(0);
    await click("[data-undeclared=OLD_TOKEN] [data-action=confirm]");
    expect(calls("secret.delete").at(-1)!.input).toEqual({ scope: "environment", environment: "staging", name: "OLD_TOKEN" });
    expect($("[data-undeclared=OLD_TOKEN]")).toBeNull();
  });

  it("generates a secret's value in the engine, never in the page", async () => {
    const id = project("/work/shop");
    file = { ...structuredClone(STAGING), secrets: [{ name: "APP_KEY" }] };
    let stored: Record<string, unknown>[] = [];
    fake.answers["secret.list"] = () => ({ secrets: structuredClone(stored) });
    fake.answers["secret.set"] = (input: { name: string }) => {
      stored = [{ name: input.name, description: null, version: 1, created_at: "t", updated_at: "t" }];
      return { name: input.name, version: 1, replaced: false, generated: true };
    };
    await open(`/projects/${id}/environments/staging`);
    await click("[data-tab=variables]");
    await click("[data-secret=APP_KEY] [data-action=generate-secret]");
    expect(calls("secret.set").at(-1)!.input).toEqual({ scope: "environment", environment: "staging", name: "APP_KEY", generate: true });
    expect(text("[data-secret=APP_KEY] [data-secret-value]")).toBe("Value set (version 1).");
    expect(text("[data-secret=APP_KEY] [data-action=generate-secret]")).toBe("Generate new value");
  });

  it("compares two environments and declares a missing secret in the second", async () => {
    const id = project("/work/shop");
    let production: Record<string, unknown> = {
      schema_version: 1, name: "production", kind: "production", target: "prod-box", deploy: { method: "compose" }, secrets: [{ name: "APP_KEY" }],
    };
    fake.answers["environment.get"] = (input: { name: string }) => ({
      state: "present", environment: structuredClone(input.name === "production" ? production : file), findings: [], defaults: DEFAULTS, server: null,
    });
    fake.answers["environment.save"] = (input: { name: string; environment: Record<string, unknown> }) => {
      if (input.name === "production") production = structuredClone(input.environment);
      return { written: [`.veltrix/environments/${input.name}.json`], config_hash: "h", approved_changes: 0 };
    };
    let missing = ["MAIL_PASSWORD"];
    fake.answers["environment.compare"] = (input: { a: string; b: string }) => ({
      a: input.a, b: input.b,
      variables: [
        { name: "APP_ENV", a: "staging", b: "production" },
        { name: "APP_DEBUG", a: "false", b: "false" },
      ],
      secrets: [
        { name: "APP_KEY", required: true, a_declared: true, b_declared: true, a_set: true, b_set: true },
        { name: "MAIL_PASSWORD", required: true, a_declared: true, b_declared: missing.length === 0, a_set: true, b_set: false },
      ],
      settings: [{ key: "policies.require_approval", a: "false", b: "true" }, { key: "processes.workers.queue.count", a: "1", b: "4" }],
      missing,
    });
    await open(`/projects/${id}/environments`);
    await click("[data-action=compare]");
    expect(calls("environment.compare").at(-1)!.input).toEqual({ a: "staging", b: "production" });
    expect(text("[data-missing]")).toContain("production is missing secrets:");
    expect(text("[data-missing-secret=MAIL_PASSWORD]")).toContain("not declared there");
    expect($("[data-variable=APP_ENV]")!.dataset.differs).toBe("true");
    expect($("[data-variable=APP_DEBUG]")!.dataset.differs).toBe("false");
    expect(cells("[data-compare=secrets] [data-secret=APP_KEY]")).toEqual(["APP_KEY", "Set", "Set"]);
    expect(cells("[data-setting='policies.require_approval']")).toEqual(["Deployments need approval", "No", "Yes"]);
    expect(cells("[data-setting='processes.workers.queue.count']")).toEqual(["queue workers", "1", "4"]);
    await axeClean();

    missing = [];
    await click("[data-missing-secret=MAIL_PASSWORD] [data-action=declare]");
    const saved = calls("environment.save").at(-1)!.input as { name: string; environment: { secrets: unknown[] } };
    expect(saved.name).toBe("production");
    expect(saved.environment.secrets).toEqual([{ name: "APP_KEY" }, { name: "MAIL_PASSWORD" }]);
    expect(text("[data-complete]")).toBe("production has every secret it needs.");
    await click("[data-action=commit-compare]");
    expect(fake.commits[id]?.at(-1)).toMatchObject({ paths: [".veltrix/environments/production.json"] });
  });
});
