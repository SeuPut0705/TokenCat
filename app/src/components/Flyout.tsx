// The compact tray flyout: cat stage, hero telemetry, update banner, the unified live feed and the footer.

import { isOsOnly } from "../format";
import { useHub } from "../hub";
import { moodLineKey } from "../i18n";
import type { HubSnapshot, SessionRecord } from "../types";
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
import { AutoStatus, HubDown, Stats, UpdateBanner } from "./Shared";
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
        <AutoStatus collectors={snapshot?.collectors ?? []} />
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
