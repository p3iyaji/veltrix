import { describe, expect, it } from "vitest";
import { COMMANDS, EngineError, createClient, type Transport } from "../index";

function core(answer: (command: string, args: Record<string, unknown>) => unknown) {
  const commands: [string, Record<string, unknown>][] = [];
  const transport: Transport = {
    invoke: async <T>(command: string, args: Record<string, unknown>) => {
      commands.push([command, args]);
      return answer(command, args) as T;
    },
    listen: async () => () => {},
  };
  return { commands, client: createClient(transport) };
}

describe("restartEngine", () => {
  it("asks the core to start the engine again", async () => {
    const { commands, client } = core(() => ({ restarted: true }));
    expect(await client.restartEngine()).toBe(true);
    expect(commands).toEqual([[COMMANDS.restart, {}]]);
  });
});

describe("deviceAuthStatus", () => {
  it("asks the core whether the device can authenticate the user", async () => {
    const answer = { supported: true, method: "local_authentication", reason: "" };
    const { commands, client } = core(() => answer);
    expect(await client.deviceAuthStatus()).toEqual(answer);
    expect(commands).toEqual([[COMMANDS.deviceAuth, {}]]);
  });
});

describe("exportAudit", () => {
  it("asks the core to show the Save dialog with a suggested name", async () => {
    const answer = { exported: true, path: "/chosen/a.jsonl", records: 3, last_hash: null };
    const { commands, client } = core(() => answer);
    expect(await client.exportAudit("veltrix-audit-2026-12-04.jsonl")).toEqual(answer);
    expect(commands).toEqual([[COMMANDS.exportAudit, { fileName: "veltrix-audit-2026-12-04.jsonl" }]]);
  });
});

describe("pickFolder", () => {
  it("asks the core to show the folder picker and gives back only the path", async () => {
    const { commands, client } = core(() => ({ path: "/work/shop" }));
    expect(await client.pickFolder()).toBe("/work/shop");
    expect(commands).toEqual([[COMMANDS.pickFolder, {}]]);
    const cancelled = core(() => ({ path: null }));
    expect(await cancelled.client.pickFolder()).toBeNull();
  });
});

describe("updates", () => {
  it("asks the core to check and install on a channel", async () => {
    const answer = { configured: true, available: true, current: "0.1.0", version: "0.2.0", notes: null, date: null };
    const { commands, client } = core(() => answer);
    expect(await client.updateCheck("beta")).toEqual(answer);
    await client.updateInstall("stable");
    expect(commands).toEqual([
      [COMMANDS.updateCheck, { channel: "beta" }],
      [COMMANDS.updateInstall, { channel: "stable" }],
    ]);
  });
});

describe("openExternal", () => {
  it("asks the core and says whether the user opened the link", async () => {
    const { commands, client } = core((_, args) => ({ opened: args.url === "https://example.com/" }));
    expect(await client.openExternal("https://example.com/")).toBe(true);
    expect(await client.openExternal("https://example.org/")).toBe(false);
    expect(commands[0]).toEqual([COMMANDS.openExternal, { url: "https://example.com/" }]);
  });

  it("rejects with the core's error code", async () => {
    const { client } = core(() => {
      throw {
        code: -32000,
        message: "LINK_NOT_ALLOWED",
        data: { code: "LINK_NOT_ALLOWED", message: "only secure web links (https:) can be opened" },
      };
    });
    const e = await client.openExternal("file:///etc/passwd").catch((x: unknown) => x);
    expect(e).toBeInstanceOf(EngineError);
    expect((e as EngineError).code).toBe("LINK_NOT_ALLOWED");
  });
});
