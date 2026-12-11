// A live, self-animating demo hub for browser previews (`?demo=1` or no Tauri IPC). It follows the real hub's
// rules: speeds exist only where a source measured them, OS-detected sessions carry no tokens, and the cat's
// mood is derived from the sessions exactly like `compute_cat_mood`.

import type {
  ActivityState,
  CatMood,
  CollectorHealth,
  HubConfig,
  HubSnapshot,
  Language,
  SessionRecord,
  SystemMetrics,
  TokenUsage,
  UpdateInfo,
} from "./types";

export const DEMO_VERSION = "2.0.0";
const HYPER_TPS = 120;
const HYPER_SESSION_COUNT = 3;

/** Deterministic noise so every preview run animates the same way. */
function mulberry32(seed: number): () => number {
  let a = seed;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

interface DemoSession {
  record: SessionRecord;
  /** Centre of the measured speed; `null` for sessions whose sources report no timing. */
  baseTps: number | null;
  /** Output tokens added per second while busy, for sessions that report usage. */
  outputRate: number;
  /** USD per output token at list price; `null` when the model has no known price. */
  outputPrice: number | null;
}

const ago = (now: number, seconds: number) => new Date(now - seconds * 1000).toISOString();

function usage(
  input: number,
  output: number,
  cacheRead: number,
  cacheWrite: number,
  reasoning: number,
  cost: number | null,
): TokenUsage {
  return {
    input_tokens: input,
    output_tokens: output,
    cache_read_tokens: cacheRead,
    cache_write_tokens: cacheWrite,
    reasoning_tokens: reasoning,
    cost_usd: cost,
  };
}

function seedSessions(now: number): DemoSession[] {
  const native = { kind: "native" } as const;
  return [
    {
      baseTps: 86.4,
      outputRate: 86,
      outputPrice: 15 / 1_000_000,
      record: {
        id: "claude-7f3a91",
        label: "TokenCat · v2-rust",
        provider: "claude_code",
        model: "claude-sonnet-5-5",
        state: "working",
        usage: usage(38_420, 61_870, 1_284_300, 96_150, 9_240, 2.36),
        speed: { output_tps: 86.4, measured: true, sample_window_ms: 2000 },
        sources: ["log_parser", "otlp"],
        process: { pid: 18244, name: "claude.exe", exe_path: null, host_env: native },
        workspace: "C:\\Users\\dev\\github\\TokenCat",
        remote_endpoint: "api.anthropic.com",
        started_at: ago(now, 2520),
        updated_at: ago(now, 1),
        last_activity_at: ago(now, 1),
      },
    },
    {
      baseTps: null,
      outputRate: 0,
      outputPrice: null,
      record: {
        id: "os:native:9312",
        label: "python · AI working",
        provider: "generic_llm",
        model: null,
        state: "working",
        usage: null,
        speed: { output_tps: null, measured: false, sample_window_ms: null },
        sources: ["os_network_detector"],
        process: { pid: 9312, name: "python.exe", exe_path: null, host_env: native },
        workspace: null,
        remote_endpoint: "api.anthropic.com",
        started_at: ago(now, 340),
        updated_at: ago(now, 2),
        last_activity_at: ago(now, 2),
      },
    },
    {
      baseTps: null,
      outputRate: 31,
      outputPrice: 10 / 1_000_000,
      record: {
        id: "codex-0b2e55",
        label: "payments-api",
        provider: "codex",
        model: "gpt-5-codex",
        state: "thinking",
        usage: usage(52_100, 18_960, 402_700, 0, 11_420, 0.74),
        speed: { output_tps: null, measured: false, sample_window_ms: null },
        sources: ["log_parser"],
        process: {
          pid: 4127,
          name: "codex",
          exe_path: null,
          host_env: { kind: "wsl", distro: "Ubuntu" },
        },
        workspace: "/home/dev/code/payments-api",
        remote_endpoint: "api.openai.com",
        started_at: ago(now, 1260),
        updated_at: ago(now, 3),
        last_activity_at: ago(now, 3),
      },
    },
    {
      baseTps: null,
      outputRate: 24,
      outputPrice: 15 / 1_000_000,
      record: {
        id: "momo-agent-f93a",
        label: "worker · ui-redesign",
        provider: "momo",
        model: "claude-sonnet-5-5",
        state: "working",
        usage: usage(21_300, 27_480, 318_900, 44_200, 0, 0.92),
        speed: { output_tps: null, measured: false, sample_window_ms: null },
        sources: ["momo_adapter"],
        process: null,
        workspace: "momo/workspaces/TokenCat",
        remote_endpoint: null,
        started_at: ago(now, 900),
        updated_at: ago(now, 4),
        last_activity_at: ago(now, 4),
      },
    },
    {
      baseTps: 41.2,
      outputRate: 41,
      outputPrice: 2 / 1_000_000,
      record: {
        id: "otlp-research-pipeline",
        label: "research-pipeline",
        provider: { custom: "langgraph-agent" },
        model: "gpt-5-mini",
        state: "working",
        usage: usage(84_600, 22_340, 0, 0, 3_180, 0.09),
        speed: { output_tps: 41.2, measured: true, sample_window_ms: 1500 },
        sources: ["otlp"],
        process: null,
        workspace: null,
        remote_endpoint: "api.openai.com",
        started_at: ago(now, 610),
        updated_at: ago(now, 2),
        last_activity_at: ago(now, 2),
      },
    },
    {
      baseTps: null,
      outputRate: 0,
      outputPrice: null,
      record: {
        id: "antigravity-5c81",
        label: "landing-page",
        provider: "antigravity",
        model: "gemini-3-pro",
        state: "waiting",
        usage: usage(12_840, 6_210, 48_300, 0, 1_960, 0.11),
        speed: { output_tps: null, measured: false, sample_window_ms: null },
        sources: ["log_parser"],
        process: { pid: 22108, name: "Antigravity.exe", exe_path: null, host_env: native },
        workspace: "C:\\Users\\dev\\github\\landing-page",
        remote_endpoint: null,
        started_at: ago(now, 3100),
        updated_at: ago(now, 95),
        last_activity_at: ago(now, 95),
      },
    },
    {
      baseTps: null,
      outputRate: 0,
      outputPrice: null,
      record: {
        id: "omp-2d9c",
        label: "dotfiles",
        provider: "omp",
        model: "claude-haiku-5-5",
        state: "idle",
        usage: usage(4_120, 2_050, 30_400, 6_800, 0, 0.03),
        speed: { output_tps: null, measured: false, sample_window_ms: null },
        sources: ["log_parser", "local_event_push"],
        process: { pid: 15520, name: "omp.exe", exe_path: null, host_env: native },
        workspace: "C:\\Users\\dev\\dotfiles",
        remote_endpoint: null,
        started_at: ago(now, 5400),
        updated_at: ago(now, 410),
        last_activity_at: ago(now, 410),
      },
    },
  ];
}

const RELEASE_NOTES: Record<Language, string> = {
  ko: "## TokenCat 2.1\n새 트레이 플라이아웃과 대시보드, 어떤 AI든 잡아내는 OS 연결 감지, GenAI OTLP 수신을 담았어요.",
  en: "## TokenCat 2.1\nA new tray flyout and dashboard, OS-level detection for any AI, and a GenAI OTLP receiver.",
};

const isBusy = (state: ActivityState) => state === "working" || state === "thinking";

/** The hub's `compute_cat_mood`. */
function computeMood(sessions: SessionRecord[]): CatMood {
  if (sessions.some((s) => s.state === "error")) return "alert";
  const busy = sessions.filter((s) => isBusy(s.state)).length;
  if (busy > 0) {
    const tps = aggregateTps(sessions);
    return busy >= HYPER_SESSION_COUNT || (tps != null && tps >= HYPER_TPS) ? "hyper" : "working";
  }
  if (sessions.some((s) => s.state === "waiting")) return "waiting";
  return sessions.some((s) => s.state !== "done") ? "idle" : "sleeping";
}

/** Sum of the measured speeds of busy sessions; `null` when none is measured. */
function aggregateTps(sessions: SessionRecord[]): number | null {
  const measured = sessions.filter((s) => isBusy(s.state) && s.speed.output_tps != null);
  if (measured.length === 0) return null;
  return measured.reduce((sum, s) => sum + (s.speed.output_tps ?? 0), 0);
}

/** What each forced mood (clicking the cat) does to the demo sessions. */
function applyMoodScenario(sessions: DemoSession[], mood: CatMood | null, base: DemoSession[]) {
  sessions.forEach((session, index) => {
    const original = base[index]?.record.state ?? "idle";
    let state: ActivityState = original;
    switch (mood) {
      case "sleeping":
        state = "done";
        break;
      case "idle":
        state = "idle";
        break;
      case "working":
        state = index === 0 ? "working" : "idle";
        break;
      case "waiting":
        state = original === "waiting" ? "waiting" : "idle";
        break;
      case "alert":
        state = index === 2 ? "error" : original;
        break;
      case "hyper":
      case null:
        break;
    }
    session.record.state = state;
  });
}

export class DemoHub {
  private readonly random = mulberry32(20260711);
  private readonly sessions: DemoSession[];
  private readonly baseline: DemoSession[];
  private readonly startedAt = Date.now();
  private baseTokens = 1_612_480;
  private baseCost = 3.18;
  private forcedMood: CatMood | null = null;
  private lastCheck = this.startedAt - 140_000;
  private eventsIngested = 1284;
  private cpu = 8;
  config: HubConfig = {
    bind_addr: "127.0.0.1:16493",
    enable_os_detector: true,
    enable_otlp: true,
    enable_momo: true,
    auto_check_updates: true,
    language: "ko",
    idle_timeout_secs: 90,
    stale_timeout_secs: 600,
    env_overrides: {},
  };

  constructor() {
    this.sessions = seedSessions(this.startedAt);
    this.baseline = seedSessions(this.startedAt);
  }

  /** Cycles the forced mood so every cat animation can be previewed. */
  cycleMood(): void {
    const order: (CatMood | null)[] = [null, "working", "waiting", "alert", "idle", "sleeping"];
    this.forceMood(order[(order.indexOf(this.forcedMood) + 1) % order.length] ?? null);
  }

  /** Puts the sessions into the scenario behind `mood` (`?mood=sleeping`); `null` returns to the live mix. */
  forceMood(mood: CatMood | null): void {
    this.forcedMood = mood;
    applyMoodScenario(this.sessions, mood, this.baseline);
  }

  /** A plausible desktop: a lightly loaded CPU that wanders, steady memory, a nearly full system drive. */
  metrics(): SystemMetrics {
    this.cpu = Math.min(24, Math.max(3, this.cpu + (this.random() - 0.5) * 6));
    return {
      cpu_percent: Math.round(this.cpu),
      ram_percent: 43 + Math.round(this.random()),
      disk_percent: 91,
    };
  }

  markChecked(): void {
    this.lastCheck = Date.now();
  }

  /** Advances the simulation by one second. */
  tick(): void {
    const now = Date.now();
    for (const session of this.sessions) {
      const { record } = session;
      if (!isBusy(record.state)) {
        if (record.speed.measured) {
          record.speed = { output_tps: null, measured: false, sample_window_ms: null };
        }
        continue;
      }
      record.updated_at = new Date(now).toISOString();
      record.last_activity_at = record.updated_at;
      if (session.baseTps != null) {
        const wobble = (this.random() - 0.5) * session.baseTps * 0.22;
        const tps = Math.max(1, session.baseTps + wobble);
        record.speed = {
          output_tps: Math.round(tps * 10) / 10,
          measured: true,
          sample_window_ms: record.speed.sample_window_ms ?? 2000,
        };
      }
      if (record.usage && session.outputRate > 0) {
        const added = Math.round(session.outputRate * (0.7 + this.random() * 0.6));
        const cost = session.outputPrice == null ? 0 : added * session.outputPrice;
        record.usage = {
          ...record.usage,
          output_tokens: record.usage.output_tokens + added,
          input_tokens: record.usage.input_tokens + Math.round(added * 0.15),
          cost_usd: record.usage.cost_usd == null ? null : record.usage.cost_usd + cost,
        };
        this.baseTokens += Math.round(added * 1.15);
        this.baseCost += cost;
      }
    }
    if (this.config.enable_otlp) this.eventsIngested += 1 + Math.floor(this.random() * 3);
  }

  snapshot(): HubSnapshot {
    const now = Date.now();
    const visible = this.sessions
      .map((s) => s.record)
      .filter((record) => {
        if (!this.config.enable_os_detector && record.sources.includes("os_network_detector")) {
          return record.sources.length > 1;
        }
        if (!this.config.enable_momo && record.provider === "momo") return false;
        if (!this.config.enable_otlp && record.sources.every((s) => s === "otlp")) return false;
        return true;
      })
      .map((record) => ({ ...record, sources: [...record.sources] }));
    const sessions = [...visible].sort(
      (a, b) => Date.parse(b.last_activity_at) - Date.parse(a.last_activity_at),
    );
    return {
      schema_version: 1,
      app_version: DEMO_VERSION,
      generated_at: new Date(now).toISOString(),
      cat_mood: computeMood(sessions),
      sessions,
      active_session_count: sessions.filter((s) => s.state !== "done").length,
      working_session_count: sessions.filter((s) => isBusy(s.state)).length,
      total_tokens_today: this.baseTokens,
      total_cost_usd_today: Math.round(this.baseCost * 100) / 100,
      aggregate_measured_tps: aggregateTps(sessions),
      collectors: this.collectors(now),
      update: this.update(),
    };
  }

  private collectors(now: number): CollectorHealth[] {
    const beat = (seconds: number) => new Date(now - seconds * 1000).toISOString();
    const { config } = this;
    const off = "disabled in settings";
    return [
      {
        name: "ingest",
        enabled: true,
        healthy: true,
        last_heartbeat: beat(2),
        detail: `listening on ${config.bind_addr}`,
        events_ingested: this.eventsIngested,
      },
      {
        name: "os-llm-detector",
        enabled: config.enable_os_detector,
        healthy: true,
        last_heartbeat: beat(config.enable_os_detector ? 3 : 0),
        detail: config.enable_os_detector ? "1 process on LLM endpoints" : off,
        events_ingested: config.enable_os_detector ? 62 : 0,
      },
      {
        name: "file-watcher",
        enabled: true,
        healthy: true,
        last_heartbeat: beat(1),
        detail: "watching 5 agent homes (1 in WSL)",
        events_ingested: 418,
      },
      {
        name: "momo",
        enabled: config.enable_momo,
        healthy: true,
        last_heartbeat: beat(config.enable_momo ? 6 : 0),
        detail: config.enable_momo ? "1 worker session" : off,
        events_ingested: config.enable_momo ? 37 : 0,
      },
      {
        name: "updater",
        enabled: config.auto_check_updates,
        healthy: true,
        last_heartbeat: new Date(this.lastCheck).toISOString(),
        detail: config.auto_check_updates ? "update 2.1.0 available" : off,
        events_ingested: config.auto_check_updates ? 1 : 0,
      },
    ];
  }

  update(): UpdateInfo {
    return {
      current_version: DEMO_VERSION,
      latest_version: "2.1.0",
      update_available: true,
      release_url: "https://github.com/seuput-inc/TokenCat/releases/tag/v2.1.0",
      asset_name: "TokenCat-Windows.zip",
      download_url: null,
      sha256: null,
      release_notes: RELEASE_NOTES[this.config.language],
      checked_at: new Date(this.lastCheck).toISOString(),
    };
  }
}
