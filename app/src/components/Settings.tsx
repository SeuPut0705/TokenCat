// Settings: theme, language, character and updates — the only things a person has to decide. Everything else
// (the local hub, every collector) runs on its defaults and is not offered here.

import type { ReactNode } from "react";

import { secondsSince, versionLabel } from "../format";
import { useHub, useNow, type ThemePreference } from "../hub";
import { relativeTime } from "../i18n";
import { CAT_SKINS } from "../skins";
import type { Language } from "../types";
import { CatFigure } from "./Cat";
import { RefreshIcon } from "./Icons";
import { Segmented, Toggle, UpdateBanner } from "./Shared";

function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="field">
      <div className="field__text">
        <span className="field__label">{label}</span>
        {hint && <span className="field__hint">{hint}</span>}
      </div>
      <div className="field__control">{children}</div>
    </div>
  );
}

export function Settings() {
  const hub = useHub();
  const { t, config, status, snapshot, saving } = hub;
  const now = useNow(5000);

  if (!config) return <p className="muted">{t("hub.starting")}</p>;

  const update = snapshot?.update ?? null;
  const checked = update ? relativeTime(t, secondsSince(update.checked_at, now)) : t("update.never");

  return (
    <div className="settings">
      <div className="settings__column">
        <section className="card">
          <header className="card__head">
            <h2 className="card__title">{t("settings.appearance")}</h2>
          </header>
          <Field label={t("settings.theme")}>
            <Segmented<ThemePreference>
              label={t("settings.theme")}
              value={hub.themePreference}
              options={[
                { value: "system", label: t("settings.theme.system") },
                { value: "light", label: t("settings.theme.light") },
                { value: "dark", label: t("settings.theme.dark") },
              ]}
              onChange={hub.setTheme}
            />
          </Field>
          <Field label={t("settings.language")}>
            <Segmented<Language>
              label={t("settings.language")}
              value={config.language}
              options={[
                { value: "ko", label: "한국어" },
                { value: "en", label: "English" },
              ]}
              onChange={(language) => void hub.saveConfig({ language }, { quiet: true })}
            />
          </Field>
        </section>

        <section className="card">
          <header className="card__head">
            <h2 className="card__title">{t("settings.updates")}</h2>
          </header>
          <Field
            label={`${t("update.current")} ${versionLabel(status?.app_version ?? snapshot?.app_version)}`}
            hint={`${t("update.lastChecked")}: ${checked}`}
          >
            <button
              type="button"
              className="button"
              onClick={hub.checkUpdate}
              disabled={hub.checking || !snapshot}
            >
              <RefreshIcon size={14} className={hub.checking ? "spin" : undefined} />
              {hub.checking ? t("update.checking") : t("update.check")}
            </button>
          </Field>
          <Field label={t("settings.autoUpdate")} hint={t("settings.autoUpdateHint")}>
            <Toggle
              label={t("settings.autoUpdate")}
              checked={config.auto_check_updates}
              disabled={saving}
              onChange={(next) => void hub.saveConfig({ auto_check_updates: next }, { quiet: true })}
            />
          </Field>
          <UpdateBanner update={update} />
        </section>

        <p className="settings__note">{t("settings.autoNote")}</p>
      </div>

      <section className="card">
        <header className="card__head">
          <h2 className="card__title">{t("settings.character")}</h2>
          <span className="card__note">{t("settings.characterHint")}</span>
        </header>
        <div className="skins" role="radiogroup" aria-label={t("settings.character")}>
          {CAT_SKINS.map((skin) => (
            <button
              key={skin}
              type="button"
              role="radio"
              aria-checked={hub.skin === skin}
              className="skin"
              onClick={() => hub.setSkin(skin)}
            >
              <span className="skin__stage" aria-hidden="true">
                <CatFigure mood="idle" skin={skin} width={132} />
              </span>
              <span className="skin__name">{t(`skin.${skin}`)}</span>
              <span className="skin__hint">{t(`skin.${skin}Hint`)}</span>
            </button>
          ))}
        </div>
      </section>
    </div>
  );
}
