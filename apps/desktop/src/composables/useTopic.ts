import type { Topic } from "@veltrix/ipc-types";
import type { EventHandler, EventsClient, SubscribeOptions } from "@veltrix/ipc-client";
import { onScopeDispose, toValue, watch, type MaybeRefOrGetter } from "vue";
import { engine } from "../ipc";

/**
 * Follows `topic`'s events while the calling component (or effect scope) lives: subscribes
 * when the topic is set, moves when it changes, and unsubscribes at the end. Replay across
 * engine reconnects is the core's (Engine Spec §4.7, E09-01).
 */
export function useTopic(
  topic: MaybeRefOrGetter<Topic | undefined>,
  handler: EventHandler,
  options: SubscribeOptions = {},
  events: EventsClient = engine.events,
): void {
  let stop: Promise<(() => Promise<void>) | undefined> = Promise.resolve(undefined);
  const end = () => {
    const previous = stop;
    stop = Promise.resolve(undefined);
    void previous.then((s) => s?.()).catch((e: unknown) => console.error("unsubscribe failed", e));
  };
  watch(
    () => toValue(topic),
    (t) => {
      end();
      if (t) {
        stop = events.subscribe(t, handler, options).catch((e: unknown) => {
          console.error(`subscribing to ${t} failed`, e);
          return undefined;
        });
      }
    },
    { immediate: true },
  );
  onScopeDispose(end);
}
