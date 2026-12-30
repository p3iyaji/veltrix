// Releases (UX S-15, FR-10; E28-01, owner decisions 2026-12-29): the Releases tab with every
// release newest first, and a release's record: what the build recorded, the versions it was
// built with, test results, the previous build with the commits since, the SBOM downloaded
// through the core's Save dialog, and deployments still to come.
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
const MINE = "0190f6a0-0000-7000-8000-00000000ws01";
let router: Router;
const LATEST = "20261229-100000-cccccccc";
const FIRST = "20261229-090000-aaaaaaaa";

function release(rid: string, extra: Record<string, unknown> = {}) {
  return {
    release_id: `id-${rid}`, rid, commit_sha: rid === LATEST ? "c".repeat(40) : "a".repeat(40), subject: rid === LATEST ? "Add invoices" : "First release",
    branch: "main", run_number: rid === LATEST ? 3 : 1, run_id: "r", run_state: "succeeded",
    digest: `sha256:${"3f2a91c0".repeat(8)}`, digest_kind: "image_id", platform: "linux/amd64", smoke_test: rid === LATEST ? "passed" : "failed",
    author: "Ada <ada@example.com>", created_at: rid === LATEST ? "2026-12-29T10:00:00.000Z" : "2026-12-29T09:00:00.000Z",
    config_hash: "cfg1".padEnd(64, "0"), dependencies_hash: "dep", catalogue_version: "2026.12.1", resolved_images: [{ ref: "php" }],
    sbom: rid === LATEST, registry_digest: null, live: [], ...extra,
  };
}

beforeEach(() => {
  fake = createFakeEngine();
  toasts.success.mockReset();
  toasts.error.mockReset();
  fake.answers["release.list"] = () => ({ releases: [release(LATEST), release(FIRST)] });
  fake.answers["release.get"] = (input: { rid: string }) => {
    if (input.rid !== LATEST && input.rid !== FIRST) {
      throw new EngineError({ code: -32000, message: "no", data: { code: "RELEASE_NOT_FOUND", message: "no", retryable: false, explanation_id: "release.not_found" } } as never);
    }
    return {
      release: release(input.rid, input.rid === LATEST
        ? {
            previous: { rid: FIRST, commit_sha: "a".repeat(40) },
            commits_since_previous: [{ sha: "c".repeat(40), subject: "Add invoices", author: "Ada" }, { sha: "b".repeat(40), subject: "Fix totals", author: "Ada" }],
            dependencies: [{ kind: "runtime", name: "php", version: "8.4" }, { kind: "service", name: "mysql", version: "8.4" }],
            tests: [{ stage_id: "tests", kind: "junit", summary: { passed: 103, failed: 2, errored: 0, skipped: 1 } }, { stage_id: "tests", kind: "coverage", summary: { lines: 84.25 } }],
            deployments: [],
          }
        : { previous: null, commits_since_previous: [], dependencies: [], tests: [], deployments: [] }),
    };
  };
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
  $<HTMLElement>(sel)!.click();
  await settled();
};
const axeClean = async () => {
  const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
  expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
};

describe("Releases", () => {
  it("is a project tab listing releases newest first", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}`);
    await click("[data-tab=project-releases]");
    expect(router.currentRoute.value.name).toBe("project-releases");
    const rows = [...document.querySelectorAll("[data-release]")].map((r) => r.getAttribute("data-release"));
    expect(rows).toEqual([LATEST, FIRST]);
    const latest = text(`[data-release='${LATEST}']`)!;
    expect(latest).toContain("run #3 · main");
    expect(latest).toContain("cccccccAdd invoices");
    expect(latest).toContain("sha256:3f2a91c03f2a");
    expect(latest).toContain("Not deployed yet");
    expect(calls("release.list").at(-1)?.meta).toMatchObject({ project_id: id });
    await axeClean();
  });

  it("shows a release's record, its previous build and commits since, and downloads its SBOM", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/releases`);
    await click(`[data-release='${LATEST}'] a`);
    expect(router.currentRoute.value.name).toBe("project-release");
    expect(calls("release.get").at(-1)!.input).toEqual({ rid: LATEST });
    expect(text("[data-digest]")).toContain(`sha256:${"3f2a91c0".repeat(8)}`);
    expect(text("[data-dependency=php]")).toBe("php 8.4");
    expect(text("[data-section=tests]")).toContain("103 passed, 2 failed, 1 skipped");
    expect(text("[data-section=tests]")).toContain("line coverage 84.3%");
    expect(text("[data-section=previous] a")).toBe(FIRST);
    expect(text("[data-commits]")).toContain("bbbbbbb Fix totals");
    expect(text("[data-section=deployments]")).toContain("Not deployed yet.");
    await axeClean();

    // The core's Save dialog: cancelled, then saved.
    await click("[data-action=download-sbom]");
    expect(calls("export_sbom").at(-1)!.input).toEqual({ projectId: id, rid: LATEST });
    expect(toasts.success).not.toHaveBeenCalled();
    fake.setExportTo("/Users/me/sbom.cdx.json");
    await click("[data-action=download-sbom]");
    expect(toasts.success).toHaveBeenCalledWith("Saved to /Users/me/sbom.cdx.json.");

    // The previous one: no SBOM, no earlier build.
    await click("[data-section=previous] a");
    expect($("[data-action=download-sbom]")).toBeNull();
    expect(text("[data-section=previous]")).toContain("This is the first release built from this branch.");
  });

  it("sends a release to an environment's server and links to the job (E28-02)", async () => {
    const id = project("/work/shop");
    // No environment is bound to a server yet.
    await open(`/projects/${id}/releases/${LATEST}`);
    expect(text("[data-transfer-none]")).toContain("No environment's target is a server on this computer yet.");

    const server = { server_id: "0190f6a0-0000-7000-8000-0000000srv01", label: "web-1", host: "203.0.113.5", how: "label" };
    fake.answers["environment.list"] = () => ({
      environments: [
        { name: "local", state: "valid", kind: "local", target: "local", local: true, domains: [], errors: 0, server: null, reason: null },
        { name: "staging", state: "valid", kind: "staging", target: "web-1", local: false, domains: [], errors: 0, server, reason: null },
        { name: "qa", state: "valid", kind: "testing", target: "ghost", local: false, domains: [], errors: 0, server: null, reason: null },
      ],
    });
    let refuse = false;
    fake.answers["release.transfer"] = () => {
      if (refuse) {
        throw new EngineError({ code: -32000, message: "no", data: { code: "TRANSFER_PLATFORM_MISMATCH", message: "release 20261229-100000-cccccccc was built for linux/amd64, but this server is arm64", retryable: false, explanation_id: "transfer.platform_mismatch" } } as never);
      }
      return { job_id: "0190f6a0-0000-7000-8000-0000000job01", state: "queued", stream: "job/0190f6a0-0000-7000-8000-0000000job01", server, app_root: "/srv/veltrix/shop/staging" };
    };
    await router.push(`/projects/${id}/releases`);
    await settled();
    await click(`[data-release='${LATEST}'] a`);
    const options = [...document.querySelectorAll("[data-field=transfer-environment] option")].map((o) => o.textContent?.trim());
    expect(options).toEqual(["staging (web-1)"]);
    await axeClean();
    await click("[data-action=send-release]");
    expect(calls("release.transfer").at(-1)).toMatchObject({ input: { rid: LATEST, environment: "staging" }, meta: { project_id: id } });
    expect(text("[data-transfer-started]")).toContain("Sending to web-1, under /srv/veltrix/shop/staging.");
    await click("[data-transfer-started] a");
    expect(router.currentRoute.value).toMatchObject({ name: "job", params: { id: "0190f6a0-0000-7000-8000-0000000job01" } });

    // Refused: the reason is shown.
    await router.push(`/projects/${id}/releases/${LATEST}`);
    await settled();
    refuse = true;
    await click("[data-action=send-release]");
    expect(text("[data-section=transfer]")).toContain("Built for a different processor");
    expect($("[data-transfer-started]")).toBeNull();
  });

  it("says when a release doesn't exist", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/releases/20261229-000000-00000000`);
    expect($("[data-section=release]")).not.toBeNull();
    expect($("[data-record]")).toBeNull();
  });
});
