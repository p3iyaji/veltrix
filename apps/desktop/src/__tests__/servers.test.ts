// Servers (UX S-18, S-19, F-6; E25-06, owner decisions 2026-12-23): the list, adding a server,
// then its steps — a key (generated, or imported through the core with a passphrase), trusting
// the host key through the native dialog, installing the key with a one-time password, checking
// the connection — and removing it. Then the server detail and change plans (S-20, S-21, N-4,
// N-5; E26-06, owner decisions 2026-12-29): inspection, preparing the server one plan at a
// time, and reviewing, approving and applying a plan.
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

const mounted: { unmount(): void }[] = [];
let router: Router;
const ID = "0190f6a0-0000-7000-8000-00000000srv1";
const FP = "SHA256:1Mq3E6S3NHQ3v1Tg0dLzZ5c1hO4l9rS4Q5o2E8xY7aE";

type Server = Record<string, unknown>;
let server: Server;
let report: Record<string, unknown> | null = null;
let templates: Record<string, unknown> = {};
let plans: Record<string, unknown>[] = [];
function fresh(): Server {
  return {
    server_id: ID, label: "web-1", host: "203.0.113.10", port: 22, login_user: "root", expected_fingerprint: null,
    os_id: null, os_version: null, arch: null, created_at: new Date(Date.now() - 60_000).toISOString(), host_key: null, key: null,
  };
}
const PLAN = "0190f6a0-0000-7000-8000-0000000plan1";
const JOB = "0190f6a0-0000-7000-8000-00000000job1";
const CORE = ["bootstrap", "docker-host", "edge-proxy"];
function notInspected() {
  return {
    inspected: false,
    next: null,
    templates: CORE.map((name) => ({ name, version: "1.0.0", purpose: `${name} purpose`, applicable: false, reason: "Inspect the server first: a plan is based on what's on it.", done: false })),
  };
}
function connected(): Server {
  return { ...fresh(), os_id: "ubuntu", os_version: "24.04", arch: "x86_64", key: { fingerprint: "SHA256:key", key_type: "Ed25519", public_key: "ssh-ed25519 AAAA" }, host_key: { fingerprint: FP, key_type: "Ed25519", trusted_at: "t" } };
}
function step(seq: number, key: string, privileged: boolean, risk = "low") {
  return {
    step_id: `s${seq}`, seq, key, description: `${key} description`, action: key, params: {},
    commands_preview: [privileged ? `sudo 'useradd' '--' 'veltrix-${seq}'` : `'true' '${seq}'`],
    privileged, risk, reverse: null, outcome: null, detail: null,
  };
}
function plan(state: string, outcome: string | null = null): Record<string, unknown> {
  return {
    plan_id: PLAN, server_id: ID, template: "bootstrap", purpose: "Set up the deploy user", based_on_inspection_hash: "h", plan_hash: "p",
    state, approval: null,
    steps: [step(1, "user.create", true, "medium"), step(2, "user.login", false)].map((x) => ({ ...x, outcome })),
  };
}
const KEY = { credential_id: "c1", public_key: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFake veltrix", fingerprint: "SHA256:key", key_type: "Ed25519" };

beforeEach(() => {
  fake = createFakeEngine();
  toasts.error.mockReset();
  server = fresh();
  report = null;
  plans = [];
  templates = notInspected();
  fake.answers["server.list"] = () => ({ servers: server ? [structuredClone(server)] : [] });
  fake.answers["server.add"] = (input: Record<string, unknown>) => {
    server = { ...fresh(), label: input.label, host: input.host, login_user: input.login_user };
    return structuredClone(server);
  };
  fake.answers["server.key.generate"] = () => {
    server.key = { fingerprint: KEY.fingerprint, key_type: "Ed25519", public_key: KEY.public_key };
    return { key: KEY };
  };
  fake.answers["server.hostkey.probe"] = () => ({
    presented: { fingerprint: FP, key_type: "Ed25519", algorithm: "ssh-ed25519", host_key_algorithm: "ssh-ed25519" },
    state: "unknown", pinned: null, expected_fingerprint: null, shared_with: [],
  });
  fake.answers["server.hostkey.trust"] = () => {
    server.host_key = { fingerprint: FP, key_type: "Ed25519", trusted_at: "t" };
    return { key: { fingerprint: FP, key_type: "Ed25519", trusted_at: "t", superseded_at: null, current: true } };
  };
  fake.answers["server.key.install"] = () => ({ installed: true, already_present: false, verified: true, user: "root" });
  fake.answers["server.check"] = () => {
    Object.assign(server, { os_id: "ubuntu", os_version: "24.04", arch: "x86_64" });
    return { os_id: "ubuntu", os_version: "24.04", os_name: "Ubuntu 24.04 LTS", arch: "x86_64", machine: "x86_64", kex: "mlkem768x25519-sha256", server: structuredClone(server) };
  };
  fake.answers["server.inspection.get"] = () => ({ report });
  fake.answers["changeplan.templates"] = () => structuredClone(templates);
  fake.answers["changeplan.list"] = () => ({ plans: structuredClone(plans) });
  fake.answers["server.hostkey.list"] = () => ({ keys: [] });
  fake.answers["server.remove"] = () => {
    server = undefined as never;
    return { removed: true };
  };
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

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
const click = async (sel: string) => {
  $<HTMLButtonElement>(sel)!.click();
  await settled();
};
const type = async (sel: string, value: string) => {
  const el = $<HTMLInputElement>(sel)!;
  el.value = value;
  el.dispatchEvent(new Event("input"));
  await settled();
};
const axeClean = async () => {
  const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
  expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
};

describe("Servers", () => {
  it("lists servers with what's known, and says when there are none", async () => {
    Object.assign(server, { port: 2222, os_id: "debian", os_version: "13", arch: "arm64", host_key: { fingerprint: FP, key_type: "Ed25519", trusted_at: "t" } });
    await open("/servers");
    expect(text("[data-server=web-1]")).toContain("root@203.0.113.10:2222");
    expect(text("[data-server=web-1] [data-os]")).toBe("debian 13 · arm64");
    expect(text("[data-server=web-1] [data-host-key]")).toBe("Trusted");
    expect(text("[data-server=web-1] [data-key]")).toBe("No key");
    await axeClean();
    for (const w of mounted.splice(0)) w.unmount();
    server = undefined as never;
    await open("/servers");
    expect($("[data-empty]")).not.toBeNull();
  });

  it("adds a server, then a key, trust, install and check, step by step", async () => {
    await open("/servers/new");
    await type("input[name=label]", "web-1");
    await type("input[name=host]", "203.0.113.10");
    await type("input[name=expected_fingerprint]", "  ");
    await axeClean();
    $<HTMLFormElement>("[data-section=new-server]")!.requestSubmit();
    await settled();
    expect(fake.calls.find((c) => c.method === "server.add")!.input).toEqual({ label: "web-1", host: "203.0.113.10", port: 22, login_user: "root" });
    expect(router.currentRoute.value.params.serverId).toBe(ID);

    // 1. A key, generated; its public part to copy.
    expect($("[data-step=key]")!.dataset.done).toBe("false");
    await click("[data-action=generate-key]");
    expect($("[data-step=key]")!.dataset.done).toBe("true");
    expect(text("[data-public-key]")).toBe(KEY.public_key);
    // Install and check wait for the host key.
    expect($("[data-step=install]")).toBeNull();

    // 2. Connect, then trust through the native dialog (the engine asks the core).
    await click("[data-action=connect]");
    expect(text("[data-presented]")).toContain(FP);
    expect(text("[data-presented]")).toContain("ssh-ed25519");
    await click("[data-action=trust]");
    expect(fake.calls.find((c) => c.method === "server.hostkey.trust")!.input).toEqual({ server_id: ID, fingerprint: FP });
    expect($("[data-step=host-key]")!.dataset.done).toBe("true");

    // 3. Install with a one-time password, cleared at once.
    await type("input[name=password]", "hunter2");
    await click("[data-action=install]");
    expect(fake.calls.find((c) => c.method === "server.key.install")!.input).toEqual({ server_id: ID, password: "hunter2" });
    expect($<HTMLInputElement>("input[name=password]")!.value).toBe("");
    expect(text("[data-installed]")).toBe("Key installed, and a key login worked.");

    // 4. Check: the OS and architecture.
    await click("[data-action=check]");
    expect(text("[data-checked]")).toBe("Connected with the key: ubuntu 24.04, x86_64.");
    await axeClean();
  });

  it("imports a key through the core, asking for its passphrase when needed", async () => {
    let asked = 0;
    fake.answers["server.key.import"] = (input: { passphrase?: string }) => {
      asked += 1;
      if (!input.passphrase) {
        throw new EngineError({ code: -32000, message: "passphrase", data: { code: "SSH_KEY_PASSPHRASE", message: "passphrase", retryable: false, explanation_id: "ssh.key_passphrase" } } as never);
      }
      server.key = { fingerprint: KEY.fingerprint, key_type: "Ed25519", public_key: KEY.public_key };
      return { key: KEY };
    };
    await open(`/servers/${ID}`);
    await click("[data-action=import-key]");
    expect(asked).toBe(1);
    expect($("input[name=passphrase]")).not.toBeNull();
    await type("input[name=passphrase]", "secret words");
    await click("[data-action=import-key]");
    expect(fake.calls.filter((c) => c.method === "import_server_key").map((c) => (c.input as { passphrase?: string }).passphrase)).toEqual([undefined, "secret words"]);
    expect($("[data-step=key]")!.dataset.done).toBe("true");
    expect(toasts.error).not.toHaveBeenCalled();
  });

  it("trusts silently from the expected fingerprint, and refuses a mismatch", async () => {
    fake.answers["server.hostkey.probe"] = () => {
      server.host_key = { fingerprint: FP, key_type: "Ed25519", trusted_at: "t" };
      return { presented: { fingerprint: FP, key_type: "Ed25519", algorithm: "ssh-ed25519", host_key_algorithm: "ssh-ed25519" }, state: "pinned_from_expected", pinned: { fingerprint: FP, key_type: "Ed25519", trusted_at: "t", superseded_at: null, current: true }, expected_fingerprint: FP, shared_with: [] };
    };
    await open(`/servers/${ID}`);
    await click("[data-action=connect]");
    expect($("[data-action=trust]")).toBeNull();
    expect($("[data-step=host-key]")!.dataset.done).toBe("true");
    fake.answers["server.hostkey.probe"] = () => {
      throw new EngineError({ code: -32000, message: "mismatch", data: { code: "SSH_HOSTKEY_MISMATCH", message: "mismatch", retryable: false, explanation_id: "ssh.hostkey_mismatch" } } as never);
    };
    await click("[data-action=connect]");
    expect(text("[data-step=host-key]")).toContain("The server's key isn't the one you expected");
  });

  it("removes a server after confirming", async () => {
    await open(`/servers/${ID}`);
    await click("[data-action=remove-server]");
    expect(fake.calls.some((c) => c.method === "server.remove")).toBe(false);
    await click("[data-action=confirm]");
    expect(fake.calls.find((c) => c.method === "server.remove")!.input).toEqual({ server_id: ID });
    expect(router.currentRoute.value.name).toBe("servers");
  });

  it("inspects a connected server, shows problems first, and offers the next plan", async () => {
    server = connected();
    fake.answers["server.inspect"] = () => ({ job_id: JOB, state: "queued", stream: "s" });
    let finished = false;
    fake.answers["job.get"] = () => ({ job: { job_id: JOB, state: finished ? "succeeded" : "running", finished_at: finished ? "t" : null, error: null, result: null } });
    await open(`/servers/${ID}`);
    // The add-server steps fold away under Connection; the detail follows.
    expect($<HTMLDetailsElement>('[data-section="connection"]')!.open).toBe(false);
    expect($('[data-empty="inspection"]')).not.toBeNull();
    expect($('[data-section="prepare"]')).toBeNull();
    expect(text('[data-template="edge-proxy"] [data-reason]')).toContain("Inspect the server first");

    await click('[data-action="inspect"]');
    expect(fake.calls.some((c) => c.method === "server.inspect")).toBe(true);
    expect($<HTMLButtonElement>('[data-action="inspect"]')!.disabled).toBe(true);
    report = {
      report_id: "r1", inspection_hash: "h", facts: {}, created_at: new Date().toISOString(),
      verdicts: [
        { id: "os", verdict: "passed", detail: "ubuntu 24.04 is supported." },
        { id: "docker", verdict: "failed", detail: "Docker isn't installed; the Docker host plan installs it." },
        { id: "veltrix_user", verdict: "warning", detail: "The veltrix user doesn't exist yet." },
      ],
    };
    templates = {
      inspected: true, next: "bootstrap",
      templates: [
        { name: "bootstrap", version: "1.0.0", purpose: "Set up the deploy user", applicable: true, reason: null, done: false },
        { name: "docker-host", version: "1.0.0", purpose: "Install Docker", applicable: true, reason: null, done: false },
        { name: "edge-proxy", version: "1.0.0", purpose: "Run the edge proxy", applicable: false, reason: "the edge proxy runs on Docker: apply the Docker host plan first", done: false },
      ],
    };
    finished = true;
    fake.emit(`job/${JOB}`, "state", { job_id: JOB, state: "succeeded" });
    await settled();
    const order = [...document.querySelectorAll("[data-verdict]")].map((e) => e.getAttribute("data-verdict"));
    expect(order).toEqual(["docker", "veltrix_user", "os"]);
    expect(text('[data-section="prepare"]')).toContain("Next: Deploy user.");
    expect($<HTMLButtonElement>('[data-action="create-edge-proxy"]')!.disabled).toBe(true);
    expect(text('[data-template="edge-proxy"] [data-reason]')).toContain("Docker host plan first");
    await axeClean();

    fake.answers["changeplan.create"] = () => plan("proposed");
    fake.answers["changeplan.get"] = () => plan("proposed");
    await click('[data-action="prepare"]');
    expect(fake.calls.find((c) => c.method === "changeplan.create")!.input).toEqual({ server_id: ID, template: "bootstrap" });
    expect(router.currentRoute.value.name).toBe("change-plan");
  });

  it("says a prepared server is ready, and opens a plan still waiting rather than making another", async () => {
    server = connected();
    report = { report_id: "r1", inspection_hash: "h", facts: {}, created_at: new Date().toISOString(), verdicts: [] };
    templates = { inspected: true, next: null, templates: CORE.map((name) => ({ name, version: "1.0.0", purpose: name, applicable: true, reason: null, done: true })) };
    await open(`/servers/${ID}`);
    expect($('[data-ready]')).not.toBeNull();

    templates = { ...templates, next: "bootstrap" };
    plans = [plan("proposed")];
    await open(`/servers/${ID}`);
    expect($('[data-action="prepare"]')).toBeNull();
    expect($('[data-action="open-next-plan"]')).not.toBeNull();
    expect(text(`[data-plan="${PLAN}"] [data-state]`)).toBe("Waiting for your approval");
  });

  it("shows a plan's sudo commands apart, approves natively, applies with a one-time password, then re-inspects", async () => {
    server = connected();
    report = { report_id: "r1", inspection_hash: "h", facts: { users: { sudo_passwordless: false } }, created_at: "t", verdicts: [] };
    let current = plan("proposed");
    fake.answers["changeplan.get"] = () => structuredClone(current);
    fake.answers["changeplan.approve"] = () => {
      current = plan("approved");
      return current;
    };
    fake.answers["changeplan.apply"] = () => {
      current = plan("applying");
      return { job_id: JOB, state: "queued", stream: "s" };
    };
    fake.answers["server.inspect"] = () => ({ job_id: "j2", state: "queued", stream: "s" });
    fake.answers["job.get"] = () => ({ job: { job_id: JOB, state: "succeeded", finished_at: "t", error: null, result: null } });
    await open(`/servers/${ID}/plans/${PLAN}`);

    expect(text("h1")).toBe("Deploy user");
    expect(text('[data-section="privileged"] h2')).toBe("1 step runs as root (sudo)");
    expect(text('[data-section="privileged"] pre')).toBe("sudo 'useradd' '--' 'veltrix-1'");
    expect(document.querySelectorAll('[data-section="steps"] li')).toHaveLength(2);
    expect(text('[data-step="user.create"] [data-risk]')).toBe("Medium risk");
    expect(text('[data-section="decide"]')).toContain("Used only for this plan, never stored.");
    expect($<HTMLButtonElement>('[data-action="approve-apply"]')!.disabled).toBe(true);
    await axeClean();

    await type('input[name="sudo_password"]', "hunter2");
    await click('[data-action="approve-apply"]');
    const methods = fake.calls.map((c) => c.method);
    expect(methods.indexOf("changeplan.approve")).toBeLessThan(methods.indexOf("changeplan.apply"));
    expect(fake.calls.find((c) => c.method === "changeplan.apply")!.input).toEqual({ plan_id: PLAN, sudo_password: "hunter2" });
    // The password is gone from the page, and the job's log is shown.
    expect($('input[name="sudo_password"]')).toBeNull();
    expect(document.body.innerHTML).not.toContain("hunter2");
    expect($('[data-section="decide"]')).toBeNull();

    current = plan("applied", "succeeded");
    fake.emit(`job/${JOB}`, "state", { job_id: JOB, state: "succeeded" });
    await settled();
    expect(text('[data-step="user.create"]')).toContain("Done");
    expect(fake.calls.filter((c) => c.method === "server.inspect")).toHaveLength(1);
    expect(text('[data-action="to-server"]')).toBe("Back to the server for the next step");
  });

  it("applies nothing when the native approval is declined", async () => {
    server = connected();
    fake.answers["changeplan.get"] = () => plan("proposed");
    fake.answers["changeplan.approve"] = () => {
      throw new EngineError({ code: "CONFIRM_DECLINED", message: "declined", retryable: false, explanation_id: "x", details: {} } as never);
    };
    fake.answers["changeplan.apply"] = () => ({ job_id: JOB, state: "queued", stream: "s" });
    await open(`/servers/${ID}/plans/${PLAN}`);
    // sudo doesn't ask for a password here: no field.
    expect($('input[name="sudo_password"]')).toBeNull();
    await click('[data-action="approve-apply"]');
    expect(fake.calls.some((c) => c.method === "changeplan.apply")).toBe(false);
  });

  it("rejects a plan after confirming, and makes an out-of-date plan again", async () => {
    server = connected();
    let current = plan("proposed");
    fake.answers["changeplan.get"] = () => structuredClone(current);
    fake.answers["changeplan.reject"] = () => {
      current = plan("rejected");
      return current;
    };
    await open(`/servers/${ID}/plans/${PLAN}`);
    await click('[data-action="reject"]');
    expect(fake.calls.some((c) => c.method === "changeplan.reject")).toBe(false);
    await click('[data-action="confirm"]');
    expect(fake.calls.some((c) => c.method === "changeplan.reject")).toBe(true);
    expect($('[data-section="decide"]')).toBeNull();

    current = plan("invalidated");
    const NEW = "0190f6a0-0000-7000-8000-0000000plan2";
    fake.answers["changeplan.create"] = () => ({ ...plan("proposed"), plan_id: NEW });
    await open(`/servers/${ID}/plans/${PLAN}`);
    expect(text('[data-banner="invalidated"]')).toContain("The server changed");
    expect($('[data-section="decide"]')).toBeNull();
    await click('[data-action="remake"]');
    expect(router.currentRoute.value.params.planId).toBe(NEW);
  });
});
