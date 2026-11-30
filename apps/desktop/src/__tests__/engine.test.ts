import { beforeEach, describe, expect, it, vi } from "vitest";

// A plain function rather than vi.fn: the spy follows returned promises, and a rejected one
// then counts as unhandled.
let answer: (cmd: string, args: unknown) => Promise<unknown> = async () => undefined;
const calls: [string, unknown][] = [];
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args: unknown) => {
    calls.push([cmd, args]);
    return answer(cmd, args);
  },
  isTauri: () => true,
}));

const { callEngine, EngineError } = await import("../engine");

describe("callEngine", () => {
  beforeEach(() => {
    calls.length = 0;
  });

  it("goes through the core's engine_call command", async () => {
    answer = async () => ({ state: "draining" });
    const r = await callEngine("engine.shutdown", { mode: "drain" });
    expect(r).toEqual({ state: "draining" });
    expect(calls).toEqual([
      ["engine_call", { method: "engine.shutdown", input: { mode: "drain" }, meta: undefined }],
    ]);
  });

  it("turns refusals into EngineError with the catalogue code", async () => {
    answer = async () => {
      throw {
        code: -32000,
        message: "the action was not confirmed",
        data: { code: "CONFIRM_DECLINED", message: "the action was not confirmed", retryable: false },
      };
    };
    const e: unknown = await callEngine("engine.shutdown", { mode: "cancel" }).catch((x: unknown) => x);
    expect(e).toBeInstanceOf(EngineError);
    expect((e as InstanceType<typeof EngineError>).code).toBe("CONFIRM_DECLINED");
  });
});
