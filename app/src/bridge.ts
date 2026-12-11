// The one seam between the UI and its host: the Tauri shell (IPC commands + events) or the in-browser demo hub.

import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { DEMO_VERSION, DemoHub } from "./demo";
import { SKIN_KEY, THEME_KEY } from "./skins";
import type {
  CatMood,
  HubConfig,
  HubSnapshot,
  HubStatus,
  SystemMetrics,
  UiPrefs,
  UpdateCheckResult,
  UpdateInfo,
  UpdateStage,
} from "./types";

type Unsubscribe = () => void;

export interface Bridge {
  readonly demo: boolean;
  getSnapshot(): Promise<HubSnapshot>;
  getConfig(): Promise<HubConfig>;
  getStatus(): Promise<HubStatus>;
  saveConfig(config: HubConfig): Promise<void>;
  checkUpdate(): Promise<UpdateInfo>;
  applyUpdate(): Promise<void>;
  setWindowMode(expanded: boolean): Promise<void>;
  minimize(): Promise<void>;
  hide(): Promise<void>;
  onSnapshot(handler: (snapshot: HubSnapshot) => void): Unsubscribe;
  onStatus(handler: (status: HubStatus) => void): Unsubscribe;
  onUpdateProgress(handler: (stage: UpdateStage) => void): Unsubscribe;
  onUpdateCheck(handler: (result: UpdateCheckResult) => void): Unsubscribe;
  getMetrics(): Promise<SystemMetrics>;
  onMetrics(handler: (metrics: SystemMetrics) => void): Unsubscribe;
  /** Tells the app's other windows that a look kept in this browser's storage changed. */
  publishUiPrefs(prefs: Partial<UiPrefs>): void;
  /** A look changed in another window. Values are unchecked: they come from outside this window. */
  onUiPrefs(handler: (prefs: Partial<Record<keyof UiPrefs, unknown>>) => void): Unsubscribe;
  /** The mini widget was clicked: open the flyout, or hide it when it is open. */
  toggleMain(): Promise<void>;
  /** Hands the window to the OS to be dragged by the pointer that is down. */
  startDrag(): Promise<void>;
  /** Demo only: cycle the cat through its moods. */
  cycleMood?(): void;
}

const UI_PREFS_EVENT = "tokencat://ui-prefs";

const hasTauri = () => "__TAURI_INTERNALS__" in window;

/** Subscribes to a Tauri event; the returned function is safe to call before the subscription resolves. */
function subscribe<T>(event: string, handler: (payload: T) => void): Unsubscribe {
  let cancelled = false;
  let unlisten: Unsubscribe | undefined;
  void listen<T>(event, (e) => handler(e.payload)).then((stop) => {
    if (cancelled) stop();
    else unlisten = stop;
  });
  return () => {
    cancelled = true;
    unlisten?.();
  };
}

function tauriBridge(): Bridge {
  return {
    demo: false,
    getSnapshot: () => invoke<HubSnapshot>("get_snapshot"),
    getConfig: () => invoke<HubConfig>("get_config"),
    getStatus: () => invoke<HubStatus>("get_hub_status"),
    saveConfig: (config) => invoke<void>("save_config", { config }),
    checkUpdate: () => invoke<UpdateInfo>("check_update_now"),
    applyUpdate: () => invoke<void>("apply_update_now"),
    setWindowMode: (expanded) => invoke<void>("set_window_mode", { expanded }),
    minimize: () => getCurrentWindow().minimize(),
    hide: () => getCurrentWindow().hide(),
    onSnapshot: (handler) => subscribe<HubSnapshot>("tokencat://snapshot", handler),
    onStatus: (handler) => subscribe<HubStatus>("tokencat://status", handler),
    onUpdateProgress: (handler) => subscribe<UpdateStage>("tokencat://update-progress", handler),
    onUpdateCheck: (handler) => subscribe<UpdateCheckResult>("tokencat://update-check", handler),
    getMetrics: () => invoke<SystemMetrics>("get_system_metrics"),
    onMetrics: (handler) => subscribe<SystemMetrics>("tokencat://metrics", handler),
    publishUiPrefs: (prefs) => void emit(UI_PREFS_EVENT, prefs),
    onUiPrefs: (handler) => subscribe(UI_PREFS_EVENT, handler),
    toggleMain: () => invoke<void>("toggle_main_window"),
    startDrag: () => getCurrentWindow().startDragging(),
  };
}

const pause = (ms: number) => new Promise<void>((resolve) => window.setTimeout(resolve, ms));

const MOODS: readonly CatMood[] = ["sleeping", "idle", "working", "hyper", "waiting", "alert"];

function demoBridge(): Bridge {
  const hub = new DemoHub();
  // `?mood=sleeping` holds the demo in one mood, for previews of a single state.
  const mood = MOODS.find((m) => m === new URLSearchParams(window.location.search).get("mood"));
  if (mood) hub.forceMood(mood);
  const metricsHandlers = new Set<(metrics: SystemMetrics) => void>();
  window.setInterval(() => {
    const metrics = hub.metrics();
    metricsHandlers.forEach((handler) => handler(metrics));
  }, 2000);
  const snapshotHandlers = new Set<(snapshot: HubSnapshot) => void>();
  const statusHandlers = new Set<(status: HubStatus) => void>();
  let expanded = false;
  const broadcast = () => {
    const snapshot = hub.snapshot();
    snapshotHandlers.forEach((handler) => handler(snapshot));
  };
  const status = (): HubStatus => ({
    running: true,
    ingest_addr: hub.config.bind_addr,
    config_path: "%LOCALAPPDATA%\\TokenCat\\v2-config.json",
    error: null,
    app_version: DEMO_VERSION,
    expanded,
  });
  window.setInterval(() => {
    hub.tick();
    broadcast();
  }, 1000);
  return {
    demo: true,
    getSnapshot: async () => hub.snapshot(),
    getConfig: async () => structuredClone(hub.config),
    getStatus: async () => status(),
    saveConfig: async (config) => {
      await pause(180);
      hub.config = structuredClone(config);
      broadcast();
      statusHandlers.forEach((handler) => handler(status()));
    },
    checkUpdate: async () => {
      await pause(900);
      hub.markChecked();
      broadcast();
      return hub.update();
    },
    applyUpdate: async () => {
      await pause(600);
      throw new Error("demo");
    },
    setWindowMode: async (next) => {
      expanded = next;
    },
    minimize: async () => {},
    hide: async () => {},
    onSnapshot: (handler) => {
      snapshotHandlers.add(handler);
      return () => snapshotHandlers.delete(handler);
    },
    onStatus: (handler) => {
      statusHandlers.add(handler);
      return () => statusHandlers.delete(handler);
    },
    onUpdateProgress: () => () => {},
    onUpdateCheck: () => () => {},
    getMetrics: async () => hub.metrics(),
    onMetrics: (handler) => {
      metricsHandlers.add(handler);
      return () => metricsHandlers.delete(handler);
    },
    // Browser tabs of one origin already tell each other through the `storage` event.
    publishUiPrefs: () => {},
    onUiPrefs: (handler) => {
      const onStorage = (event: StorageEvent) => {
        if (event.key === THEME_KEY) handler({ theme: event.newValue ?? "system" });
        else if (event.key === SKIN_KEY) handler({ skin: event.newValue });
      };
      window.addEventListener("storage", onStorage);
      return () => window.removeEventListener("storage", onStorage);
    },
    toggleMain: async () => {},
    startDrag: async () => {},
    cycleMood: () => {
      hub.cycleMood();
      broadcast();
    },
  };
}

/** The Tauri shell when its IPC is present and `?demo=1` is not set; the demo hub otherwise. */
export function createBridge(): Bridge {
  const forced = new URLSearchParams(window.location.search).get("demo") === "1";
  return hasTauri() && !forced ? tauriBridge() : demoBridge();
}
