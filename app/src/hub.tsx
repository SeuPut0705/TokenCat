// App state: the hub's snapshot / config / status, plus UI preferences (theme, mode, tab) and transient
// feedback. Components read it through `useHub()`.

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";

import { createBridge, type Bridge } from "./bridge";
import { versionLabel } from "./format";
import { translator, type Translate } from "./i18n";
import { THEME_KEY, isCatSkin, storeSkin, storedSkin, type CatSkin } from "./skins";
import type {
  HubConfig,
  HubSnapshot,
  HubStatus,
  Language,
  SystemMetrics,
  UpdateInfo,
  UpdateStage,
} from "./types";

export type ThemePreference = "system" | "light" | "dark";
export type ResolvedTheme = "light" | "dark";
export type WindowMode = "flyout" | "dashboard";
export type DashboardTab = "dashboard" | "settings";

export interface Toast {
  id: number;
  text: string;
  tone: "info" | "good" | "bad";
}

interface HubContextValue {
  demo: boolean;
  snapshot: HubSnapshot | null;
  config: HubConfig | null;
  status: HubStatus | null;
  language: Language;
  t: Translate;
  themePreference: ThemePreference;
  theme: ResolvedTheme;
  setTheme(preference: ThemePreference): void;
  /** The mascot's coat, kept on this computer. */
  skin: CatSkin;
  setSkin(skin: CatSkin): void;
  mode: WindowMode;
  tab: DashboardTab;
  /** Switches the window between flyout and dashboard, optionally landing on a tab. */
  openMode(mode: WindowMode, tab?: DashboardTab): void;
  setTab(tab: DashboardTab): void;
  /** Saves a config change; resolves to whether it was accepted. */
  saveConfig(patch: Partial<HubConfig>, options?: { quiet?: boolean }): Promise<boolean>;
  saving: boolean;
  updateStage: UpdateStage | null;
  applyUpdate(): void;
  checking: boolean;
  checkUpdate(): void;
  toast: Toast | null;
  notify(text: string, tone?: Toast["tone"]): void;
  /** Mini widget: open the flyout, or hide it when it is open. */
  toggleMain(): void;
  /** Mini widget: let the OS drag the window by the pointer that is down. */
  startDrag(): void;
  minimize(): void;
  hide(): void;
  cycleMood?: () => void;
}

const HubContext = createContext<HubContextValue | null>(null);
/** The host itself, for the few hooks that subscribe to it directly. */
const BridgeContext = createContext<Bridge | null>(null);

export function useHub(): HubContextValue {
  const value = useContext(HubContext);
  if (!value) throw new Error("useHub must be used inside <HubProvider>");
  return value;
}

const isThemePreference = (value: unknown): value is ThemePreference =>
  value === "system" || value === "light" || value === "dark";

function storedTheme(): ThemePreference {
  try {
    const value = window.localStorage.getItem(THEME_KEY);
    return isThemePreference(value) ? value : "system";
  } catch {
    return "system";
  }
}

/** Preview overrides for screenshots and browser previews: `?lang=en&theme=light&view=settings&skin=cheese`. */
function previewParams() {
  const params = new URLSearchParams(window.location.search);
  const lang = params.get("lang");
  const theme = params.get("theme");
  const view = params.get("view");
  const skin = params.get("skin");
  return {
    language: lang === "ko" || lang === "en" ? (lang as Language) : null,
    theme: theme === "light" || theme === "dark" ? (theme as ThemePreference) : null,
    mode: view === "dashboard" || view === "settings" ? ("dashboard" as const) : null,
    tab: view === "settings" ? ("settings" as const) : null,
    skin: isCatSkin(skin) ? skin : null,
  };
}

function useSystemDark(): boolean {
  const query = useMemo(() => window.matchMedia("(prefers-color-scheme: dark)"), []);
  const [dark, setDark] = useState(query.matches);
  useEffect(() => {
    const onChange = (event: MediaQueryListEvent) => setDark(event.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, [query]);
  return dark;
}

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

export function HubProvider({ children }: { children: ReactNode }) {
  const bridgeRef = useRef<Bridge | null>(null);
  bridgeRef.current ??= createBridge();
  const bridge = bridgeRef.current;
  const preview = useMemo(previewParams, []);

  const [snapshot, setSnapshot] = useState<HubSnapshot | null>(null);
  const [config, setConfig] = useState<HubConfig | null>(null);
  const [status, setStatus] = useState<HubStatus | null>(null);
  const [themePreference, setThemePreference] = useState<ThemePreference>(
    () => preview.theme ?? storedTheme(),
  );
  const [skin, setSkinState] = useState<CatSkin>(() => preview.skin ?? storedSkin());
  const [mode, setMode] = useState<WindowMode>(preview.mode ?? "flyout");
  const [tab, setTab] = useState<DashboardTab>(preview.tab ?? "dashboard");
  const [saving, setSaving] = useState(false);
  const [updateStage, setUpdateStage] = useState<UpdateStage | null>(null);
  const [checking, setChecking] = useState(false);
  const [toast, setToast] = useState<Toast | null>(null);

  const systemDark = useSystemDark();
  const theme: ResolvedTheme =
    themePreference === "system" ? (systemDark ? "dark" : "light") : themePreference;
  const language: Language = config?.language ?? preview.language ?? "ko";
  const t = useMemo(() => translator(language), [language]);
  const tRef = useRef(t);
  tRef.current = t;

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.lang = language;
  }, [theme, language]);

  const notify = useCallback((text: string, tone: Toast["tone"] = "info") => {
    setToast({ id: Date.now(), text, tone });
  }, []);
  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 3200);
    return () => window.clearTimeout(timer);
  }, [toast]);

  const reportCheck = useCallback(
    (info: UpdateInfo) => {
      const text = info.update_available
        ? tRef.current("update.found", { version: versionLabel(info.latest_version) })
        : tRef.current("update.upToDate");
      notify(text, info.update_available ? "info" : "good");
    },
    [notify],
  );

  // Initial load, then live snapshots and status from the host.
  useEffect(() => {
    let alive = true;
    const refresh = () => {
      bridge.getSnapshot().then(
        (next) => alive && setSnapshot(next),
        () => alive && setSnapshot(null),
      );
    };
    const load = async () => {
      const [nextStatus, nextConfig] = await Promise.all([bridge.getStatus(), bridge.getConfig()]);
      if (!alive) return;
      setStatus(nextStatus);
      if (bridge.demo && preview.language && preview.language !== nextConfig.language) {
        const overridden = { ...nextConfig, language: preview.language };
        await bridge.saveConfig(overridden);
        if (alive) setConfig(overridden);
      } else {
        setConfig(nextConfig);
      }
      if (!bridge.demo && nextStatus.expanded) setMode("dashboard");
      refresh();
    };
    void load();
    const stops = [
      bridge.onSnapshot((next) => setSnapshot(next)),
      bridge.onStatus((next) => {
        setStatus(next);
        if (!next.running) setSnapshot(null);
        void bridge.getConfig().then((value) => alive && setConfig(value));
        if (next.running) refresh();
      }),
      bridge.onUpdateProgress((stage) => setUpdateStage(stage)),
      bridge.onUpdateCheck((result) => {
        if (result.info) reportCheck(result.info);
        else notify(`${tRef.current("update.checkFailed")}: ${result.error ?? ""}`, "bad");
      }),
    ];
    return () => {
      alive = false;
      stops.forEach((stop) => stop());
    };
  }, [bridge, preview, notify, reportCheck]);

  const setTheme = useCallback(
    (preference: ThemePreference) => {
      setThemePreference(preference);
      try {
        window.localStorage.setItem(THEME_KEY, preference);
      } catch {
        // Private mode: the preference just lasts for this session.
      }
      bridge.publishUiPrefs({ theme: preference });
    },
    [bridge],
  );

  const setSkin = useCallback(
    (next: CatSkin) => {
      setSkinState(next);
      storeSkin(next);
      bridge.publishUiPrefs({ skin: next });
    },
    [bridge],
  );

  // The theme and coat follow changes made in the app's other window (flyout / dashboard ↔ mini widget).
  useEffect(
    () =>
      bridge.onUiPrefs((prefs) => {
        if (isThemePreference(prefs.theme)) setThemePreference(prefs.theme);
        if (isCatSkin(prefs.skin)) setSkinState(prefs.skin);
      }),
    [bridge],
  );

  const openMode = useCallback(
    (next: WindowMode, nextTab?: DashboardTab) => {
      if (nextTab) setTab(nextTab);
      else if (next === "dashboard") setTab("dashboard");
      setMode(next);
      bridge.setWindowMode(next === "dashboard").catch((error: unknown) => {
        notify(errorText(error), "bad");
      });
    },
    [bridge, notify],
  );

  const saveConfig = useCallback(
    async (patch: Partial<HubConfig>, options?: { quiet?: boolean }) => {
      if (!config) return false;
      const previous = config;
      const next = { ...config, ...patch };
      setConfig(next);
      setSaving(true);
      try {
        await bridge.saveConfig(next);
        if (!options?.quiet) notify(tRef.current("settings.saved"), "good");
        return true;
      } catch (error) {
        setConfig(previous);
        notify(`${tRef.current("settings.saveFailed")}: ${errorText(error)}`, "bad");
        return false;
      } finally {
        setSaving(false);
      }
    },
    [bridge, config, notify],
  );

  const applyUpdate = useCallback(() => {
    if (updateStage) return;
    setUpdateStage("downloading");
    if (bridge.demo) {
      // Walk through the stages so the flow can be previewed, then say plainly that nothing was installed.
      window.setTimeout(() => setUpdateStage("installing"), 1100);
      window.setTimeout(() => {
        setUpdateStage(null);
        notify(tRef.current("update.demo"));
      }, 2200);
      return;
    }
    bridge.applyUpdate().catch((error: unknown) => {
      setUpdateStage(null);
      notify(`${tRef.current("update.failed")}: ${errorText(error)}`, "bad");
    });
  }, [bridge, notify, updateStage]);

  const checkUpdate = useCallback(() => {
    if (checking) return;
    setChecking(true);
    bridge
      .checkUpdate()
      .then(reportCheck, (error: unknown) => {
        notify(`${tRef.current("update.checkFailed")}: ${errorText(error)}`, "bad");
      })
      .finally(() => setChecking(false));
  }, [bridge, checking, notify, reportCheck]);

  const value: HubContextValue = {
    demo: bridge.demo,
    snapshot,
    config,
    status,
    language,
    t,
    themePreference,
    theme,
    setTheme,
    skin,
    setSkin,
    mode,
    tab,
    openMode,
    setTab,
    saveConfig,
    saving,
    updateStage,
    applyUpdate,
    checking,
    checkUpdate,
    toast,
    notify,
    toggleMain: () => void bridge.toggleMain(),
    startDrag: () => void bridge.startDrag(),
    minimize: () => void bridge.minimize(),
    hide: () => void bridge.hide(),
    cycleMood: bridge.cycleMood,
  };
  return (
    <BridgeContext.Provider value={bridge}>
      <HubContext.Provider value={value}>{children}</HubContext.Provider>
    </BridgeContext.Provider>
  );
}

/** The system's load, refreshed as the host samples it; `null` until the first sample arrives. */
export function useMetrics(): SystemMetrics | null {
  const bridge = useContext(BridgeContext);
  const [metrics, setMetrics] = useState<SystemMetrics | null>(null);
  useEffect(() => {
    if (!bridge) return;
    let alive = true;
    bridge.getMetrics().then(
      (next) => alive && setMetrics((current) => current ?? next),
      () => {},
    );
    const stop = bridge.onMetrics(setMetrics);
    return () => {
      alive = false;
      stop();
    };
  }, [bridge]);
  return metrics;
}

/** A clock that re-renders its caller every `intervalMs`, for relative times. */
export function useNow(intervalMs = 1000): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), intervalMs);
    return () => window.clearInterval(timer);
  }, [intervalMs]);
  return now;
}
