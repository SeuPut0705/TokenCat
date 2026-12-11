// The compact tray flyout: cat stage, hero telemetry, update banner, the unified live feed and the footer.

import { isOsOnly } from "../format";
import { useHub } from "../hub";
import { moodLineKey } from "../i18n";
import type { CollectorHealth, HubSnapshot, SessionRecord } from "../types";
import { CatStage } from "./Cat";
import { GearIcon } from "./Icons";
import {
  Avatar,
  SourceChips,
  Speed,
  StateTag,
  Tokens,
  sessionSubtitle,
  sessionTitle,
} from "./SessionParts";
import { HubDown, Stats, UpdateBanner } from "./Shared";
import { TopBar } from "./TopBar";

function FeedRow({ session }: { session: SessionRecord }) {
  const { t } = useHub();
  const subtitle = sessionSubtitle(session);
  return (
    <li className="row" data-state={session.state} data-os={isOsOnly(session) || undefined}>
      <Avatar session={session} />
      <div className="row__main">
        <div className="row__title">
          <span className="row__name">{sessionTitle(session, t)}</span>
          {subtitle && <span className="row__label">{subtitle}</span>}
        </div>
        <div className="row__meta">
          <StateTag state={session.state} t={t} />
          <SourceChips session={session} t={t} />
        </div>
      </div>
      <div className="row__nums">
        <Speed session={session} t={t} />
        <Tokens session={session} t={t} />
      </div>
    </li>
  );
}

/** Short pill names; the hub's collector names stay as they are everywhere else. */
const PILL_NAMES: Record<string, string> = { "os-llm-detector": "os-llm" };
const PILL_ORDER = ["ingest", "os-llm-detector", "file-watcher", "momo", "updater"];

export function collectorStatus(collector: CollectorHealth): "off" | "ok" | "bad" {
  if (!collector.enabled) return "off";
  return collector.healthy ? "ok" : "bad";
}

function CollectorPills({ collectors }: { collectors: CollectorHealth[] }) {
  const { t } = useHub();
  const sorted = [...collectors].sort((a, b) => rank(a.name) - rank(b.name));
  return (
    <ul className="pills" aria-label={t("collectors.title")}>
      {sorted.map((collector) => {
        const status = collectorStatus(collector);
        const label = t(
          status === "ok"
            ? "collectors.healthy"
            : status === "bad"
              ? "collectors.unhealthy"
              : "collectors.disabled",
        );
        return (
          <li
            key={collector.name}
            className="pill"
            data-status={status}
            title={`${collector.name} · ${label}${collector.detail ? ` · ${collector.detail}` : ""}`}
          >
            <span className="pill__dot" aria-hidden="true" />
            {PILL_NAMES[collector.name] ?? collector.name}
            <span className="sr-only">{label}</span>
          </li>
        );
      })}
    </ul>
  );
}

function rank(name: string): number {
  const index = PILL_ORDER.indexOf(name);
  return index === -1 ? PILL_ORDER.length : index;
}

function Feed({ snapshot }: { snapshot: HubSnapshot }) {
  const { t } = useHub();
  return (
    <section className="feed" aria-label={t("feed.title")}>
      <header className="feed__head">
        <h2 className="eyebrow">{t("feed.title")}</h2>
        <span className="eyebrow eyebrow--count">{snapshot.sessions.length}</span>
      </header>
      {snapshot.sessions.length === 0 ? (
        <div className="empty">
          <p className="empty__title">{t("feed.empty")}</p>
          <p className="empty__hint">{t("feed.emptyHint")}</p>
        </div>
      ) : (
        <ul className="feed__list">
          {snapshot.sessions.map((session) => (
            <FeedRow key={session.id} session={session} />
          ))}
        </ul>
      )}
    </section>
  );
}

export function Flyout() {
  const { snapshot, status, t, demo, cycleMood, openMode } = useHub();
  return (
    <div className="flyout">
      <TopBar />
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
          <UpdateBanner update={snapshot.update} />
          <Feed snapshot={snapshot} />
        </>
      ) : (
        <HubDown status={status} />
      )}
      <footer className="flyout__foot">
        <CollectorPills collectors={snapshot?.collectors ?? []} />
        <button
          type="button"
          className="icon-button"
          onClick={() => openMode("dashboard", "settings")}
          aria-label={t("app.settings")}
          title={t("app.settings")}
        >
          <GearIcon />
        </button>
      </footer>
    </div>
  );
}
