// Small pieces every session view shares: the provider avatar, state tag, source / environment / host chips
// and the honest speed and token readouts.

import {
  DASH,
  SOURCE_BADGE,
  envChip,
  formatTokens,
  formatTps,
  hostChip,
  isBusy,
  isOsOnly,
  processShortName,
  providerKey,
  providerMonogram,
  providerName,
  sortedSources,
  totalTokens,
} from "../format";
import { stateKey, type Translate } from "../i18n";
import type { ActivityState, SessionRecord } from "../types";

/** The provider's display name; an OS-detected process reads `<app> · AI working`. */
export function sessionTitle(session: SessionRecord, t: Translate): string {
  if (isOsOnly(session)) {
    const app = session.process ? processShortName(session.process.name) : null;
    if (!app) return session.label;
    // "AI working" is only true while the connection is busy.
    return isBusy(session) ? t("feed.osLabel", { app }) : `${app} · AI`;
  }
  return providerName(session.provider);
}

/** The project / session label next to the title; `null` when it would only repeat the title. */
export function sessionSubtitle(session: SessionRecord): string | null {
  if (isOsOnly(session)) return null;
  const label = session.label.trim();
  return label && label !== providerName(session.provider) ? label : null;
}

export function Avatar({ session }: { session: SessionRecord }) {
  const os = isOsOnly(session);
  return (
    <span
      className="avatar"
      data-provider={os ? "os" : providerKey(session.provider)}
      data-state={session.state}
      aria-hidden="true"
    >
      <span className="avatar__mono">{os ? "OS" : providerMonogram(session.provider)}</span>
      <span className="avatar__dot" />
    </span>
  );
}

export function StateTag({ state, t }: { state: ActivityState; t: Translate }) {
  return (
    <span className="state" data-state={state}>
      <span className="state__dot" aria-hidden="true" />
      {t(stateKey(state))}
    </span>
  );
}

interface ChipsProps {
  session: SessionRecord;
  t: Translate;
  /** Show the LLM host for every session (dashboard) instead of only OS-detected ones (flyout). */
  allHosts?: boolean;
}

/** Source micro-badges, then the environment chip, then the LLM host. */
export function SourceChips({ session, t, allHosts }: ChipsProps) {
  const env = envChip(session.process?.host_env);
  const host = allHosts || isOsOnly(session) ? hostChip(session) : null;
  return (
    <span className="chips">
      {sortedSources(session.sources).map((source) => (
        <span key={source} className="badge" data-source={source} title={t(`source.${source}`)}>
          {SOURCE_BADGE[source]}
        </span>
      ))}
      {env && <span className="chip chip--env">{env}</span>}
      {host && <span className="chip chip--host">{host}</span>}
    </span>
  );
}

/** Measured tokens per second, or a dash with the reason why there is no number. */
export function Speed({ session, t }: { session: SessionRecord; t: Translate }) {
  const tps = isBusy(session) ? session.speed.output_tps : null;
  if (tps == null) {
    const why = isOsOnly(session) ? t("feed.osUnknown") : t("feed.unmeasured");
    return (
      <span className="num num--none" title={isBusy(session) ? why : undefined}>
        {DASH}
      </span>
    );
  }
  return (
    <span className="num">
      {formatTps(tps)}
      <span className="num__unit">tok/s</span>
    </span>
  );
}

export function Tokens({ session, t }: { session: SessionRecord; t: Translate }) {
  const total = totalTokens(session.usage);
  if (total == null) {
    return (
      <span className="num num--none" title={isOsOnly(session) ? t("feed.osUnknown") : undefined}>
        {DASH}
      </span>
    );
  }
  return <span className="num">{formatTokens(total)}</span>;
}
