import { mount } from "@vue/test-utils";
import { describe, expect, it } from "vitest";
import EngineStatus from "../components/EngineStatus.vue";

describe("EngineStatus", () => {
  it("shows the running engine", () => {
    const w = mount(EngineStatus, {
      props: {
        status: { state: "connected", engine_version: "0.1.0", pid: 1, protocol: "1.0", reused: true },
      },
    });
    expect(w.text()).toContain("Engine 0.1.0 running (already started)");
  });

  it("shows diagnostics when the engine can't be started", () => {
    const w = mount(EngineStatus, {
      props: {
        status: {
          state: "failed",
          diagnostics: {
            reason: "the engine exited during start-up with code 1",
            exit_code: 1,
            log_path: "/logs/engine-2026-11-30.log",
            log_tail: ['{"level":"INFO","fields":{"message":"engine ready"}}'],
            stderr_path: "/logs/engine-stderr.log",
            stderr_tail: ["veltrix-engine: can't prepare the runtime directory"],
            doctor_command: "/app/veltrix-engine doctor",
          },
        },
      },
    });
    expect(w.get("[role=alert]").text()).toContain("exited during start-up");
    expect(w.text()).toContain("/app/veltrix-engine doctor");
    expect(w.get("pre").text()).toContain("runtime directory");
    expect(w.get("details").text()).toContain("engine ready");
  });
});
