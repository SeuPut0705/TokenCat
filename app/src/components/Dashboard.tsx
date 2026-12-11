// The expanded dashboard: the cat and totals on the left; the filterable live sessions (or the settings) on
// the right. Detection is automatic, so it shows up only as a one-line status.

import { Fragment, useMemo, useState } from "react";

import {
  DASH,
  envChip,
  formatCost,
  formatTokens,
  hostChip,
  isBusy,
  isOsOnly,
  processShortName,
  secondsSince,
} from "../format";
import { useHub, useNow } from "../hub";
import { moodLineKey, relativeTime, type MessageKey } from "../i18n";
import type { HubSnapshot, SessionRecord, TokenUsage } from "../types";
import { CatStage } from "./Cat";
import { ChevronIcon } from "./Icons";
import {
  Avatar,
  SourceChips,
  Speed,
  StateTag,
  Tokens,
  sessionSubtitle,
  sessionTitle,
} from "./SessionParts";
import { Settings } from "./Settings";
import { AutoStatus, HubDown, Stats, UpdateBanner } from "./Shared";
import { TopBar } from "./TopBar";

// ---------------------------------------------------------------------------------------------------------
// Token breakdown
// ---------------------------------------------------------------------------------------------------------

type UsagePart = "input" | "output" | "cacheRead" | "cacheWrite";

const PARTS: { part: UsagePart; field: keyof TokenUsage }[] = [
  { part: "input", field: "input_tokens" },
  { part: "output", field: "output_tokens" },
  { part: "cacheRead", field: "cache_read_tokens" },
  { part: "cacheWrite", field: "cache_write_tokens" },
];

function sumUsage(sessions: SessionRecord[]): TokenUsage | null {
  const reported = sessions.flatMap((s) => (s.usage ? [s.usage] : []));
  if (reported.length === 0) return null;
  const total: TokenUsage = {
    input_tokens: 0,
    output_tokens: 0,
    cache_read_tokens: 0,
    cache_write_tokens: 0,
    reasoning_tokens: 0,
    cost_usd: null,
  };
  for (const usage of reported) {
    total.input_tokens += usage.input_tokens;
    total.output_tokens += usage.output_tokens;
    total.cache_read_tokens += usage.cache_read_tokens;
    total.cache_write_tokens += usage.cache_write_tokens;
    total.reasoning_tokens += usage.reasoning_tokens;
    if (usage.cost_usd != null) total.cost_usd = (total.cost_usd ?? 0) + usage.cost_usd;
  }
  return total;
}

/** Input / output / cache read / cache write as one stacked bar and a legend; reasoning is listed apart
 *  because it is already counted inside output. */
function TokenBreakdown({ usage, compact }: { usage: TokenUsage | null; compact?: boolean }) {
  const { t } = useHub();
  if (!usage) return <p className="muted">{t("tokens.none")}</p>;
  const values = PARTS.map(({ part, field }) => ({ part, value: Number(usage[field] ?? 0) }));
  const total = values.reduce((sum, item) => sum + item.value, 0);
  const share = (value: number) => (total === 0 ? 0 : (value / total) * 100);
  return (
    <div className="breakdown" data-compact={compact || undefined}>
      <div className="breakdown__bar" role="img" aria-label={t("tokens.title")}>
        {values
          .filter((item) => item.value > 0)
          .map((item) => (
            <span
              key={item.part}
              className="breakdown__seg"
              data-part={item.part}
              style={{ flexGrow: item.value }}
            />
          ))}
      </div>
      <dl className="breakdown__legend">
        {values.map((item) => (
          <div key={item.part} className="breakdown__item">
            <dt>
              <span className="breakdown__swatch" data-part={item.part} aria-hidden="true" />
              {t(`tokens.${item.part}`)}
            </dt>
            <dd>
              <span className="num">{formatTokens(item.value)}</span>
              <span className="breakdown__share">{share(item.value).toFixed(0)}%</span>
            </dd>
          </div>
        ))}
        <div className="breakdown__item breakdown__item--sub">
          <dt>
            <span className="breakdown__swatch" data-part="reasoning" aria-hidden="true" />
            {t("tokens.reasoning")}
          </dt>
          <dd>
            <span className="num">{formatTokens(usage.reasoning_tokens)}</span>
            <span className="breakdown__share">{t("tokens.reasoningNote")}</span>
          </dd>
        </div>
      </dl>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------------------------------------

type Filter = "all" | "working" | "agents" | "os" | "momo";

const FILTERS: Record<Filter, (session: SessionRecord) => boolean> = {
  all: () => true,
  working: isBusy,
  agents: (s) => !isOsOnly(s) && s.provider !== "momo",
  os: isOsOnly,
  momo: (s) => s.provider === "momo" || s.sources.includes("momo_adapter"),
};

const FILTER_ORDER: Filter[] = ["all", "working", "agents", "os", "momo"];

function SessionDetail({ session, now }: { session: SessionRecord; now: number }) {
  const { t } = useHub();
  const env = envChip(session.process?.host_env);
  const process = session.process
    ? `${processShortName(session.process.name)}${session.process.pid == null ? "" : ` · pid ${session.process.pid}`}`
    : DASH;
  const facts: [MessageKey, string][] = [
    ["detail.process", process],
    ["detail.environment", env ?? t("detail.native")],
    ["detail.endpoint", hostChip(session) ?? DASH],
    ["detail.workspace", session.workspace ?? DASH],
    ["detail.started", relativeTime(t, secondsSince(session.started_at, now))],
    ["detail.lastActivity", relativeTime(t, secondsSince(session.last_activity_at, now))],
  ];
  if (session.speed.sample_window_ms != null) {
    facts.push(["detail.window", `${(session.speed.sample_window_ms / 1000).toFixed(1)} s`]);
  }
  return (
    <div className="detail">
      <div className="detail__usage">
        {session.usage ? (
          <TokenBreakdown usage={session.usage} compact />
        ) : (
          <p className="muted">{t("feed.osUnknown")}</p>
        )}
      </div>
      <dl className="detail__facts">
        {facts.map(([key, value]) => (
          <div key={key}>
            <dt>{t(key)}</dt>
            <dd title={value}>{value}</dd>
          </div>
        ))}
        <div>
          <dt>{t("detail.sources")}</dt>
          <dd>{session.sources.map((source) => t(`source.${source}`)).join(" · ")}</dd>
        </div>
      </dl>
    </div>
  );
}

function SessionsCard({ snapshot }: { snapshot: HubSnapshot }) {
  const { t } = useHub();
  const now = useNow(5000);
  const [filter, setFilter] = useState<Filter>("all");
  const [openId, setOpenId] = useState<string | null>(null);
  const counts = useMemo(() => {
    const result = {} as Record<Filter, number>;
    for (const key of FILTER_ORDER) result[key] = snapshot.sessions.filter(FILTERS[key]).length;
    return result;
  }, [snapshot.sessions]);
  const sessions = snapshot.sessions.filter(FILTERS[filter]);
  return (
    <section className="card sessions">
      <header className="card__head">
        <h2 className="card__title">{t("feed.title")}</h2>
        <div className="filters" role="tablist" aria-label={t("feed.title")}>
          {FILTER_ORDER.map((key) => (
            <button
              key={key}
              type="button"
              role="tab"
              aria-selected={filter === key}
              className="filters__item"
              onClick={() => setFilter(key)}
            >
              {t(`filter.${key}`)}
              <span className="filters__count">{counts[key]}</span>
            </button>
          ))}
        </div>
      </header>
      <div className="sessions__scroll">
        {sessions.length === 0 ? (
          <div className="empty">
            <p className="empty__title">
              {t(snapshot.sessions.length === 0 ? "feed.empty" : "feed.emptyFilter")}
            </p>
            {snapshot.sessions.length === 0 && <p className="empty__hint">{t("feed.emptyHint")}</p>}
          </div>
        ) : (
          <table className="table">
            <thead>
              <tr>
                <th scope="col">{t("table.session")}</th>
                <th scope="col">{t("table.source")}</th>
                <th scope="col">{t("table.state")}</th>
                <th scope="col" className="table__num">
                  {t("table.speed")}
                </th>
                <th scope="col" className="table__num">
                  {t("table.tokens")}
                </th>
                <th scope="col" className="table__num">
                  {t("table.cost")}
                </th>
                <th scope="col" aria-hidden="true" />
              </tr>
            </thead>
            <tbody>
              {sessions.map((session) => {
                const open = openId === session.id;
                // An OS-detected process has no project or model; its pid is what identifies it.
                const subtitle =
                  isOsOnly(session) && session.process?.pid != null
                    ? `pid ${session.process.pid}`
                    : sessionSubtitle(session);
                return (
                  <Fragment key={session.id}>
                    <tr
                      className="table__row"
                      data-open={open || undefined}
                      data-state={session.state}
                      onClick={() => setOpenId(open ? null : session.id)}
                    >
                      <td>
                        <div className="cell-session">
                          <Avatar session={session} />
                          <div className="cell-session__text">
                            <span className="row__name">{sessionTitle(session, t)}</span>
                            <span className="cell-session__sub">
                              {[subtitle, session.model].filter(Boolean).join(" · ") || DASH}
                            </span>
                          </div>
                        </div>
                      </td>
                      <td>
                        <SourceChips session={session} t={t} allHosts />
                      </td>
                      <td>
                        <StateTag state={session.state} t={t} />
                      </td>
                      <td className="table__num">
                        <Speed session={session} t={t} />
                      </td>
                      <td className="table__num">
                        <Tokens session={session} t={t} />
                      </td>
                      <td className="table__num">
                        <span
                          className={
                            session.usage?.cost_usd == null ? "num num--none" : "num"
                          }
                        >
                          {formatCost(session.usage?.cost_usd)}
                        </span>
                      </td>
                      <td className="table__chevron">
                        <button
                          type="button"
                          className="icon-button icon-button--small"
                          aria-expanded={open}
                          aria-label={sessionTitle(session, t)}
                          onClick={(event) => {
                            event.stopPropagation();
                            setOpenId(open ? null : session.id);
                          }}
                        >
                          <ChevronIcon size={14} />
                        </button>
                      </td>
                    </tr>
                    {open && (
                      <tr className="table__detail">
                        <td colSpan={7}>
                          <SessionDetail session={session} now={now} />
                        </td>
                      </tr>
                    )}
                  </Fragment>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
    </section>
  );
}

// ---------------------------------------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------------------------------------

export function Dashboard() {
  const { snapshot, status, t, tab, demo, cycleMood } = useHub();
  const total = useMemo(() => (snapshot ? sumUsage(snapshot.sessions) : null), [snapshot]);
  return (
    <div className="dashboard">
      <TopBar />
      <div className="dashboard__body">
        <aside className="dashboard__aside">
          {snapshot ? (
            <>
              <CatStage
                mood={snapshot.cat_mood}
                line={t(moodLineKey(snapshot.cat_mood), {
                  n:
                    snapshot.cat_mood === "idle"
                      ? snapshot.active_session_count
                      : snapshot.working_session_count,
                })}
                t={t}
                onCatClick={demo ? cycleMood : undefined}
                catTitle={demo ? t("app.demoHint") : undefined}
              />
              <Stats snapshot={snapshot} />
              <section className="card">
                <header className="card__head">
                  <h2 className="card__title">{t("tokens.title")}</h2>
                  <span className="card__note">{t("tokens.scope")}</span>
                </header>
                <TokenBreakdown usage={total} />
              </section>
              <UpdateBanner update={snapshot.update} />
              <AutoStatus collectors={snapshot.collectors} />
            </>
          ) : (
            <HubDown status={status} />
          )}
        </aside>
        <main className="dashboard__main">
          {tab === "settings" ? (
            <Settings />
          ) : (
            <>
              {snapshot ? (
                <SessionsCard snapshot={snapshot} />
              ) : (
                <section className="card sessions">
                  <HubDown status={status} />
                </section>
              )}
            </>
          )}
        </main>
      </div>
    </div>
  );
}
