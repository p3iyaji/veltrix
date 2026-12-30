import type { Event, EventsSubscribeResult, MethodTypes, Topic } from "@veltrix/ipc-types";
import {
  call,
  deviceAuthStatus,
  exportAudit,
  exportLog,
  exportSbom,
  importServerKey,
  pickFolder,
  onUpdateProgress,
  updateCheck,
  updateInstall,
  engineError,
  openExternal,
  restartEngine,
  type AuditExport,
  type LogExport,
  type SbomExport,
  type ServerKeyImport,
  type UpdateChannel,
  type UpdateCheck,
  type UpdateProgress,
  type DeviceAuthSupport,
  type PageMeta,
  type PageMethod,
} from "./client";
import { COMMANDS, EVENTS, type Transport } from "./transport";

/** Called with each event of a topic, in seq order, once per epoch. */
export type EventHandler = (event: Event) => void;

/** A topic whose replay was cut short: page the missing events in with `logs.read`. */
export interface Incomplete {
  topic: Topic;
  epoch: string;
  /** The topic's latest seq when the replay started. */
  lastSeq: number;
}

export interface SubscribeOptions {
  /**
   * Replay events after this seq first. Applies when the topic's first subscriber subscribes;
   * later subscribers to the same topic get live events.
   */
  afterSeq?: number;
  /** The epoch `afterSeq` was seen in, so the engine can tell if the topic started again. */
  epoch?: string;
  /** The engine couldn't replay everything (now, or after a reconnect). */
  onIncomplete?: (info: Incomplete) => void;
}

interface Subscriber {
  handler: EventHandler;
  onIncomplete?: (info: Incomplete) => void;
}

interface TopicState {
  subscribers: Set<Subscriber>;
  /** The last event delivered: events at or below it in the same epoch are repeats. */
  last?: { epoch: string; seq: number };
}

/**
 * Engine events (Engine Spec §4.7) through the core, which keeps the engine connection and
 * resubscribes with replay when it reconnects. Each topic is subscribed once however many
 * handlers want it, and handlers see each event once per epoch.
 */
export class EventsClient {
  private readonly topics = new Map<Topic, TopicState>();
  private started?: Promise<void>;

  constructor(private readonly transport: Transport) {}

  /**
   * Calls `handler` with `topic`'s events. Resolves once the engine has the subscription, or
   * at once if the engine is away (the subscription stands, and events follow when it is
   * back). Resolves to a function that ends this subscription.
   */
  async subscribe(
    topic: Topic,
    handler: EventHandler,
    options: SubscribeOptions = {},
  ): Promise<() => Promise<void>> {
    await this.start();
    const subscriber: Subscriber = { handler, onIncomplete: options.onIncomplete };
    let state = this.topics.get(topic);
    const first = !state;
    if (!state) {
      state = { subscribers: new Set() };
      this.topics.set(topic, state);
    }
    state.subscribers.add(subscriber);
    const unsubscribe = () => this.drop(topic, subscriber);
    if (!first) return unsubscribe;

    const wanted: Record<string, unknown> = { topic };
    if (options.afterSeq !== undefined) wanted.after_seq = options.afterSeq;
    if (options.epoch !== undefined) wanted.epoch = options.epoch;
    try {
      const result = await this.transport.invoke<EventsSubscribeResult>(COMMANDS.subscribe, {
        topics: [wanted],
      });
      this.resumed(result);
    } catch (e) {
      const err = engineError(e);
      if (err.code !== "ENGINE_UNAVAILABLE") {
        state.subscribers.delete(subscriber);
        if (state.subscribers.size === 0) this.topics.delete(topic);
        throw err;
      }
    }
    return unsubscribe;
  }

  /** Topics with at least one subscriber. */
  subscribed(): Topic[] {
    return [...this.topics.keys()];
  }

  private start(): Promise<void> {
    this.started ??= (async () => {
      await this.transport.listen<Event>(EVENTS.event, (e) => this.deliver(e));
      await this.transport.listen<EventsSubscribeResult>(EVENTS.resumed, (r) => this.resumed(r));
    })();
    return this.started;
  }

  private deliver(event: Event): void {
    const state = this.topics.get(event.topic);
    if (!state) return;
    const { seq, epoch } = event;
    if (state.last && state.last.epoch === epoch && seq <= state.last.seq) return;
    state.last = { epoch, seq };
    for (const s of [...state.subscribers]) {
      try {
        s.handler(event);
      } catch (e) {
        // One failing handler doesn't keep the event from the others.
        console.error(`event handler for ${event.topic} failed`, e);
      }
    }
  }

  private resumed(result: EventsSubscribeResult): void {
    for (const t of result.topics) {
      if (t.complete) continue;
      const info: Incomplete = { topic: t.topic, epoch: result.epoch, lastSeq: t.last_seq };
      for (const s of this.topics.get(t.topic)?.subscribers ?? []) s.onIncomplete?.(info);
    }
  }

  private async drop(topic: Topic, subscriber: Subscriber): Promise<void> {
    const state = this.topics.get(topic);
    if (!state?.subscribers.delete(subscriber) || state.subscribers.size > 0) return;
    this.topics.delete(topic);
    try {
      await this.transport.invoke(COMMANDS.unsubscribe, { topics: [topic] });
    } catch (e) {
      const err = engineError(e);
      if (err.code !== "ENGINE_UNAVAILABLE") throw err;
    }
  }
}

/** The engine IPC for the page: typed calls and event subscriptions. */
export interface EngineClient {
  call<M extends PageMethod>(
    method: M,
    input: MethodTypes[M]["input"],
    meta?: PageMeta,
  ): Promise<MethodTypes[M]["result"]>;
  readonly events: EventsClient;
  /** Opens an `https:` link in the browser once the user has seen it ({@link openExternal}). */
  openExternal(url: string): Promise<boolean>;
  /** Starts a stopped or failed engine again ({@link restartEngine}). */
  restartEngine(): Promise<boolean>;
  /** Whether this device can authenticate the user ({@link deviceAuthStatus}). */
  deviceAuthStatus(): Promise<DeviceAuthSupport>;
  /** Exports the audit log where the user chooses ({@link exportAudit}). */
  exportAudit(fileName: string): Promise<AuditExport>;
  /** Exports a job's log where the user chooses ({@link exportLog}). */
  exportLog(jobId: string, fileName: string): Promise<LogExport>;
  /** Exports a release's SBOM where the user chooses ({@link exportSbom}). */
  exportSbom(projectId: string, rid: string): Promise<SbomExport>;
  /** Imports a server's private key from a file the user picks ({@link importServerKey}). */
  importServerKey(serverId: string, passphrase?: string, replace?: boolean): Promise<ServerKeyImport>;
  /** Lets the user choose a folder ({@link pickFolder}). */
  pickFolder(): Promise<string | null>;
  /** Looks for a newer version ({@link updateCheck}). */
  updateCheck(channel: UpdateChannel): Promise<UpdateCheck>;
  /** Installs it and restarts ({@link updateInstall}). */
  updateInstall(channel: UpdateChannel): Promise<void>;
  /** Follows an install's progress ({@link onUpdateProgress}). */
  onUpdateProgress(handler: (p: UpdateProgress) => void): Promise<() => void>;
}

/** A client over `transport` (Tauri's invoke and listen in the app). */
export function createClient(transport: Transport): EngineClient {
  return {
    call: (method, input, meta) => call(transport, method, input, meta),
    events: new EventsClient(transport),
    openExternal: (url) => openExternal(transport, url),
    restartEngine: () => restartEngine(transport),
    deviceAuthStatus: () => deviceAuthStatus(transport),
    exportAudit: (fileName) => exportAudit(transport, fileName),
    exportLog: (jobId, fileName) => exportLog(transport, jobId, fileName),
    exportSbom: (projectId, rid) => exportSbom(transport, projectId, rid),
    importServerKey: (serverId, passphrase, replace) => importServerKey(transport, serverId, passphrase, replace),
    pickFolder: () => pickFolder(transport),
    updateCheck: (channel) => updateCheck(transport, channel),
    updateInstall: (channel) => updateInstall(transport, channel),
    onUpdateProgress: (handler) => onUpdateProgress(transport, handler),
  };
}
