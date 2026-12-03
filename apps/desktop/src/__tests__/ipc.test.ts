import { describe, expect, it, vi } from "vitest";

// A plain function rather than vi.fn: the spy follows returned promises, and a rejected one
// then counts as unhandled.
let answer: (cmd: string, args: unknown) => Promise<unknown> = async () => undefined;
const calls: [string, unknown][] = [];
const listeners = new Map<string, (e: { payload: unknown }) => void>();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args: unknown) => {
    calls.push([cmd, args]);
    return answer(cmd, args);
  },
  isTauri: () => true,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (event: string, handler: (e: { payload: unknown }) => void) => {
    listeners.set(event, handler);
    return () => listeners.delete(event);
  },
}));

const { engine } = await import("../ipc");
const { EngineError } = await import("@veltrix/ipc-client");

describe("the engine client over Tauri", () => {
  it("calls through the core's engine_call command", async () => {
    answer = async () => ({ state: "draining" });
    expect(await engine.call("engine.shutdown", { mode: "drain" })).toEqual({ state: "draining" });
    expect(calls.at(-1)).toEqual([
      "engine_call",
      { method: "engine.shutdown", input: { mode: "drain" }, meta: undefined },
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
    const e: unknown = await engine.call("engine.shutdown", { mode: "cancel" }).catch((x: unknown) => x);
    expect(e).toBeInstanceOf(EngineError);
    expect((e as InstanceType<typeof EngineError>).code).toBe("CONFIRM_DECLINED");
  });

  it("subscribes through events_subscribe and hands over the core's events", async () => {
    answer = async () => ({ epoch: "e1", topics: [{ topic: "engine", replayed: 0, complete: true, last_seq: 0 }] });
    const got: unknown[] = [];
    await engine.events.subscribe("engine", (e) => got.push(e.type));
    expect(calls.at(-1)).toEqual(["events_subscribe", { topics: [{ topic: "engine" }] }]);
    listeners.get("engine-event")?.({
      payload: { topic: "engine", seq: 1, epoch: "e1", ts: "t", type: "state", data: {} },
    });
    expect(got).toEqual(["state"]);
  });
});
