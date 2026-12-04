import type { EventsClient } from "@veltrix/ipc-client";
import { describe, expect, it } from "vitest";
import { effectScope, nextTick, ref } from "vue";
import { useTopic } from "../composables/useTopic";

/** Records subscriptions and their ends. */
function fakeEvents() {
  const log: string[] = [];
  const events = {
    async subscribe(topic: string) {
      log.push(`+${topic}`);
      return async () => {
        log.push(`-${topic}`);
      };
    },
  } as unknown as EventsClient;
  return { log, events };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

describe("useTopic", () => {
  it("follows the topic while its scope lives", async () => {
    const { log, events } = fakeEvents();
    const topic = ref<string | undefined>("job/a");
    const scope = effectScope();
    scope.run(() => useTopic(topic, () => {}, {}, events));
    await settle();
    expect(log).toEqual(["+job/a"]);

    topic.value = "job/b";
    await nextTick();
    await settle();
    // The next topic doesn't wait for the previous one's end.
    expect([...log].sort()).toEqual(["+job/a", "+job/b", "-job/a"]);

    topic.value = undefined;
    await nextTick();
    await settle();
    scope.stop();
    await settle();
    expect([...log].sort()).toEqual(["+job/a", "+job/b", "-job/a", "-job/b"]);
  });
});
