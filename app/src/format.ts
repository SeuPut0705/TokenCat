import type {
  HostEnvironment,
  ProviderKind,
  SessionRecord,
  SourceKind,
  TokenUsage,
} from "./types";

/** Shown wherever a value is genuinely unknown. Never replaced by a guess. */
export const DASH = "—";

export function formatTokens(value: number | null | undefined): string {
  if (value == null) return DASH;
  if (value >= 1_000_000_000) return `${trim(value / 1_000_000_000, 2)}B`;
  if (value >= 1_000_000) return `${trim(value / 1_000_000, 2)}M`;
  if (value >= 10_000) return `${trim(value / 1_000, 1)}k`;
  return value.toLocaleString("en-US");
}

function trim(value: number, digits: number): string {
  return value.toFixed(digits).replace(/\.?0+$/, "");
}

/** Measured tokens per second, or the dash. */
export function formatTps(value: number | null | undefined): string {
  if (value == null) return DASH;
  return value >= 100 ? value.toFixed(0) : value.toFixed(1);
}

/** A measured speed for the mini widget (`128/s`, `4.3/s`, `12k/s`), or the dash. */
export function formatRate(value: number | null | undefined): string {
  if (value == null) return DASH;
  if (value >= 10_000) return `${trim(value / 1_000, 1)}k/s`;
  return `${value >= 10 ? value.toFixed(0) : value.toFixed(1)}/s`;
}

export function formatCost(value: number | null | undefined): string {
  if (value == null) return DASH;
  if (value > 0 && value < 0.01) return "<$0.01";
  return `$${value.toFixed(2)}`;
}

export function totalTokens(usage: TokenUsage | null): number | null {
  if (!usage) return null;
  return (
    usage.input_tokens + usage.output_tokens + usage.cache_read_tokens + usage.cache_write_tokens
  );
}

const PROVIDER_NAMES: Record<string, string> = {
  claude_code: "Claude Code",
  codex: "Codex",
  omp: "omp/Pi",
  momo: "Momo",
  antigravity: "Antigravity",
  open_code: "OpenCode",
  cursor: "Cursor",
  gemini: "Gemini",
  qwen: "Qwen",
  cline: "Cline",
  ollama: "Ollama",
  lm_studio: "LM Studio",
  generic_llm: "AI",
};

export function providerKey(provider: ProviderKind): string {
  return typeof provider === "string" ? provider : "custom";
}

export function providerName(provider: ProviderKind): string {
  return typeof provider === "string" ? (PROVIDER_NAMES[provider] ?? provider) : provider.custom;
}

/** Two-character monogram for the provider avatar. */
export function providerMonogram(provider: ProviderKind): string {
  const known: Record<string, string> = {
    claude_code: "CC",
    codex: "CX",
    omp: "π",
    momo: "MO",
    antigravity: "AG",
    open_code: "OC",
    cursor: "CU",
    gemini: "GE",
    qwen: "QW",
    cline: "CL",
    ollama: "OL",
    lm_studio: "LM",
    generic_llm: "AI",
  };
  if (typeof provider === "string") return known[provider] ?? "AI";
  const letters = provider.custom.replace(/[^\p{L}\p{N}]+/gu, " ").trim().split(/\s+/);
  const first = letters[0] ?? "";
  const second = letters[1] ?? "";
  return ((first[0] ?? "?") + (second[0] ?? first[1] ?? "")).toUpperCase();
}

/** True when only the OS network detector saw this session: no tokens, no speed, by design. */
export function isOsOnly(session: SessionRecord): boolean {
  return session.sources.length > 0 && session.sources.every((s) => s === "os_network_detector");
}

export function isBusy(session: SessionRecord): boolean {
  return session.state === "working" || session.state === "thinking";
}

/** The sources in precedence order (most trustworthy first). */
const SOURCE_ORDER: SourceKind[] = [
  "log_parser",
  "otlp",
  "local_event_push",
  "momo_adapter",
  "os_network_detector",
];

export function sortedSources(sources: SourceKind[]): SourceKind[] {
  return [...sources].sort((a, b) => SOURCE_ORDER.indexOf(a) - SOURCE_ORDER.indexOf(b));
}

export const SOURCE_BADGE: Record<SourceKind, string> = {
  log_parser: "LOG",
  otlp: "OTLP",
  local_event_push: "EVENTS",
  momo_adapter: "MOMO",
  os_network_detector: "OS",
};

/** `WSL · Ubuntu` / `SSH · host`; `null` for the native machine. */
export function envChip(env: HostEnvironment | undefined): string | null {
  if (!env || env.kind === "native") return null;
  return env.kind === "wsl" ? `WSL · ${env.distro}` : `Remote · ${env.host}`;
}

const LOOPBACK = new Set(["127.0.0.1", "localhost", "::1"]);

/** The LLM host chip; a local runtime on loopback is named instead of showing a bare address. */
export function hostChip(session: SessionRecord): string | null {
  const host = session.remote_endpoint;
  if (!host) return null;
  if (LOOPBACK.has(host)) {
    const local = session.provider === "ollama" || session.provider === "lm_studio";
    return local ? `${providerName(session.provider)} · local` : "localhost";
  }
  return host;
}

/** Executable name without directories or `.exe`. */
export function processShortName(name: string): string {
  const base = name.split(/[\\/]/).pop()?.trim() ?? "";
  return base.replace(/\.exe$/i, "") || "process";
}

/** First meaningful line of release notes, without markdown markers. */
export function releaseSummary(notes: string | null): string | null {
  if (!notes) return null;
  for (const raw of notes.split(/\r?\n/)) {
    // Headings only repeat the version; the first sentence under them says what changed.
    if (/^\s*#/.test(raw)) continue;
    const line = raw.replace(/^[>*\-\s]+/, "").replace(/[*_`]/g, "").trim();
    if (line.length >= 4 && !/^sha-?256/i.test(line)) {
      return line.length > 120 ? `${line.slice(0, 119)}…` : line;
    }
  }
  return null;
}

export function versionLabel(version: string | null | undefined): string {
  if (!version) return DASH;
  return version.startsWith("v") ? version : `v${version}`;
}

/** Seconds since an ISO timestamp, clamped at zero. */
export function secondsSince(iso: string | null | undefined, now: number): number | null {
  if (!iso) return null;
  const at = Date.parse(iso);
  if (Number.isNaN(at)) return null;
  return Math.max(0, Math.round((now - at) / 1000));
}
