import type { Event, EventsSubscribeResult } from "@veltrix/ipc-types";
import { describe, expect, it } from "vitest";
import { COMMANDS, EVENTS, EngineError, createClient, type Transport } from "../index";

/** A core that records commands and lets the test send events. */
class FakeCore implements Transport {
  readonly commands: [string, Record<string, unknown>][] = [];
  readonly listeners = new Map<string, ((p: unknown) => void)[]>();
  answer: (command: string, args: Record<string, unknown>) => unknown = (command, args) =>
    command === COMMANDS.subscribe ? subscribed(args) : {};

  async invoke<T>(command: string, args: Record<string, unknown>): Promise<T> {
    this.commands.push([command, args]);
    return this.answer(command, args) as T;
  }

  async listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
    const list = this.listeners.get(event) ?? [];
    list.push(handler as (p: unknown) => void);
    this.listeners.set(event, list);
    return () => {};
  }

  emit(event: string, payload: unknown): void {
    for (const h of this.listeners.get(event) ?? []) h(payload);
  }

  event(topic: string, seq: number, epoch = "e1"): void {
    const e: Event = { topic, seq, epoch, ts: "t", type: "state", data: {} };
    this.emit(EVENTS.event, e);
  }
}

function subscribed(args: Record<string, unknown>, complete = true): EventsSubscribeResult {
  const topics = args.topics as { topic: string }[];
  return {
    epoch: "e1",
    topics: topics.map((t) => ({ topic: t.topic, replayed: 0, complete, last_seq: 5 })),
  };
}

function refusal(code: string) {
  return { code: -32000, message: code, data: { code, message: code, retryable: false } };
}

describe("events", () => {
  it("subscribes a topic once and delivers each event once per epoch", async () => {
    const core = new FakeCore();
    const { events } = createClient(core);
    const a: number[] = [];
    const b: number[] = [];
    const stopA = await events.subscribe("engine", (e) => a.push(e.seq), { afterSeq: 3 });
    const stopB = await events.subscribe("engine", (e) => b.push(e.seq));
    expect(core.commands).toEqual([[COMMANDS.subscribe, { topics: [{ topic: "engine", after_seq: 3 }] }]]);

    for (const seq of [4, 5, 5, 6]) core.event("engine", seq);
    core.event("engine", 1, "e2"); // the engine restarted: a new epoch counts again
    core.event("job/other", 9);
    expect(a).toEqual([4, 5, 6, 1]);
    expect(b).toEqual([4, 5, 6, 1]);

    await stopA();
    expect(core.commands).toHaveLength(1);
    await stopB();
    expect(core.commands[1]).toEqual([COMMANDS.unsubscribe, { topics: ["engine"] }]);
    core.event("engine", 2, "e2");
    expect(b).toEqual([4, 5, 6, 1]);
  });

  it("keeps a subscription made while the engine is away", async () => {
    const core = new FakeCore();
    core.answer = () => {
      throw refusal("ENGINE_UNAVAILABLE");
    };
    const { events } = createClient(core);
    const got: number[] = [];
    await events.subscribe("engine", (e) => got.push(e.seq));
    core.event("engine", 1);
    expect(got).toEqual([1]);
    expect(events.subscribed()).toEqual(["engine"]);
  });

  it("drops a refused subscription and reports the code", async () => {
    const core = new FakeCore();
    core.answer = () => {
      throw refusal("PROTOCOL_INVALID_PARAMS");
    };
    const { events } = createClient(core);
    const e = await events.subscribe("nope", () => {}).catch((x: unknown) => x);
    expect(e).toBeInstanceOf(EngineError);
    expect((e as EngineError).code).toBe("PROTOCOL_INVALID_PARAMS");
    expect(events.subscribed()).toEqual([]);
  });

  it("reports a replay that was cut short, now and after a reconnect", async () => {
    const core = new FakeCore();
    core.answer = (_c, args) => subscribed(args, false);
    const { events } = createClient(core);
    const cut: unknown[] = [];
    await events.subscribe("job/a", () => {}, { afterSeq: 0, onIncomplete: (i) => cut.push(i) });
    core.emit(EVENTS.resumed, subscribed({ topics: [{ topic: "job/a" }] }, false));
    expect(cut).toEqual([
      { topic: "job/a", epoch: "e1", lastSeq: 5 },
      { topic: "job/a", epoch: "e1", lastSeq: 5 },
    ]);
  });

  it("goes on delivering when a handler throws", async () => {
    const core = new FakeCore();
    const { events } = createClient(core);
    const got: number[] = [];
    const quiet = console.error;
    console.error = () => {};
    try {
      await events.subscribe("engine", () => {
        throw new Error("boom");
      });
      await events.subscribe("engine", (e) => got.push(e.seq));
      core.event("engine", 6);
    } finally {
      console.error = quiet;
    }
    expect(got).toEqual([6]);
  });
});

describe("call", () => {
  it("goes through engine_call and turns refusals into EngineError", async () => {
    const core = new FakeCore();
    core.answer = () => ({ state: "draining" });
    const client = createClient(core);
    expect(await client.call("engine.shutdown", { mode: "drain" })).toEqual({ state: "draining" });
    expect(core.commands[0]).toEqual([
      COMMANDS.call,
      { method: "engine.shutdown", input: { mode: "drain" }, meta: undefined },
    ]);
    core.answer = () => {
      throw refusal("CONFIRM_DECLINED");
    };
    const e = await client.call("engine.shutdown", { mode: "cancel" }).catch((x: unknown) => x);
    expect((e as EngineError).code).toBe("CONFIRM_DECLINED");
  });
});
