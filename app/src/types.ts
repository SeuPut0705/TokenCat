// Wire types of the hub, mirroring `crates/tokencat-core/src/model.rs` (serde `snake_case`).

export type SourceKind =
  | "log_parser"
  | "otlp"
  | "local_event_push"
  | "momo_adapter"
  | "os_network_detector";

export type NamedProvider =
  | "claude_code"
  | "codex"
  | "omp"
  | "momo"
  | "antigravity"
  | "open_code"
  | "cursor"
  | "gemini"
  | "qwen"
  | "cline"
  | "ollama"
  | "lm_studio"
  | "generic_llm";

export type ProviderKind = NamedProvider | { custom: string };

export type ActivityState = "working" | "thinking" | "waiting" | "idle" | "done" | "error";

export type CatMood = "sleeping" | "idle" | "working" | "hyper" | "waiting" | "alert";

export type HostEnvironment =
  | { kind: "native" }
  | { kind: "wsl"; distro: string }
  | { kind: "remote"; host: string };

export interface ProcessInfo {
  pid: number | null;
  name: string;
  exe_path: string | null;
  host_env: HostEnvironment;
}

export interface TokenUsage {
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_write_tokens: number;
  /** A subset of `output_tokens`; never added to totals again. */
  reasoning_tokens: number;
  cost_usd: number | null;
}

/** `output_tps` is non-null only when `measured` is true. */
export interface SpeedMeasurement {
  output_tps: number | null;
  measured: boolean;
  sample_window_ms: number | null;
}

export interface SessionRecord {
  id: string;
  label: string;
  provider: ProviderKind;
  model: string | null;
  state: ActivityState;
  /** `null` when no source knows token counts (OS-only detection). */
  usage: TokenUsage | null;
  speed: SpeedMeasurement;
  sources: SourceKind[];
  process: ProcessInfo | null;
  workspace: string | null;
  remote_endpoint: string | null;
  started_at: string;
  updated_at: string;
  last_activity_at: string;
}

export interface CollectorHealth {
  name: string;
  enabled: boolean;
  healthy: boolean;
  last_heartbeat: string | null;
  detail: string | null;
  events_ingested: number;
}

export interface UpdateInfo {
  current_version: string;
  latest_version: string | null;
  update_available: boolean;
  release_url: string | null;
  asset_name: string | null;
  download_url: string | null;
  sha256: string | null;
  release_notes: string | null;
  checked_at: string;
}

export interface HubSnapshot {
  schema_version: number;
  app_version: string;
  generated_at: string;
  cat_mood: CatMood;
  sessions: SessionRecord[];
  active_session_count: number;
  working_session_count: number;
  total_tokens_today: number;
  total_cost_usd_today: number | null;
  /** Sum of measured speeds of busy sessions; `null` when none is measured. */
  aggregate_measured_tps: number | null;
  collectors: CollectorHealth[];
  update: UpdateInfo | null;
}

export type Language = "ko" | "en";

export interface HubConfig {
  bind_addr: string;
  enable_os_detector: boolean;
  enable_otlp: boolean;
  enable_momo: boolean;
  auto_check_updates: boolean;
  language: Language;
  idle_timeout_secs: number;
  stale_timeout_secs: number;
  env_overrides: Record<string, string>;
}

/** What the shell reports about the hub besides snapshots (`get_hub_status`). */
export interface HubStatus {
  running: boolean;
  ingest_addr: string | null;
  config_path: string | null;
  error: string | null;
  app_version: string;
  expanded: boolean;
}

/** Whole-system load in percent, sampled by the shell every two seconds (`get_system_metrics`). */
export interface SystemMetrics {
  cpu_percent: number;
  ram_percent: number;
  disk_percent: number;
}

/** Looks kept per computer rather than in the hub's config; every window follows a change to them. */
export interface UiPrefs {
  theme: "system" | "light" | "dark";
  skin: "snow" | "cheese" | "tuxedo" | "calico";
}

export type UpdateStage = "downloading" | "installing" | "restarting";

export interface UpdateCheckResult {
  info: UpdateInfo | null;
  error: string | null;
}
