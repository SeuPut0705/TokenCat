// Settings: language, theme, collector toggles, the hub's bind address and updates. Every change is saved
// through `save_config` right away; only the bind address waits for an explicit Apply.

import { useEffect, useState, type ReactNode } from "react";

import { secondsSince, versionLabel } from "../format";
import { useHub, useNow, type ThemePreference } from "../hub";
import { relativeTime } from "../i18n";
import type { HubConfig, Language } from "../types";
import { RefreshIcon } from "./Icons";
import { Segmented, Toggle, UpdateBanner } from "./Shared";

/** `127.0.0.1:16493`, `localhost` is not accepted by the hub (it parses a socket address). */
function isLoopbackAddr(value: string): boolean {
  const match = /^(?:(127(?:\.\d{1,3}){3})|\[(::1)\]):(\d{1,5})$/.exec(value.trim());
  if (!match) return false;
  const port = Number(match[3]);
  const octets = match[1]?.split(".").map(Number) ?? [];
  return port <= 65535 && octets.every((octet) => octet <= 255);
}

function Field({
  label,
  hint,
  children,
  stacked,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
  stacked?: boolean;
}) {
  return (
    <div className="field" data-stacked={stacked || undefined}>
      <div className="field__text">
        <span className="field__label">{label}</span>
        {hint && <span className="field__hint">{hint}</span>}
      </div>
      <div className="field__control">{children}</div>
    </div>
  );
}

type ToggleKey = "enable_os_detector" | "enable_otlp" | "enable_momo" | "auto_check_updates";

export function Settings() {
  const hub = useHub();
  const { t, config, status, snapshot, saving } = hub;
  const now = useNow(5000);
  const savedBind = config?.bind_addr;
  const [bind, setBind] = useState(savedBind ?? "");
  useEffect(() => {
    if (savedBind != null) setBind(savedBind);
  }, [savedBind]);

  if (!config) return <p className="muted">{t("hub.starting")}</p>;

  const bindChanged = bind.trim() !== config.bind_addr;
  const bindValid = isLoopbackAddr(bind);
  const toggle = (key: ToggleKey, label: string, hint: string) => (
    <Field label={label} hint={hint}>
      <Toggle
        label={label}
        checked={config[key]}
        disabled={saving}
        onChange={(next) => void hub.saveConfig({ [key]: next } as Partial<HubConfig>)}
      />
    </Field>
  );
  const update = snapshot?.update ?? null;
  const checked = update ? relativeTime(t, secondsSince(update.checked_at, now)) : t("update.never");

  return (
    <div className="settings">
      <div className="settings__column">
      <section className="card">
        <header className="card__head">
          <h2 className="card__title">{t("settings.general")}</h2>
        </header>
        <Field label={t("settings.language")} hint={t("settings.languageHint")}>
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
      </section>

      <section className="card">
        <header className="card__head">
          <h2 className="card__title">{t("settings.hub")}</h2>
        </header>
        <Field label={t("settings.bind")} hint={t("settings.bindHint")} stacked>
          <form
            className="inline-form"
            onSubmit={(event) => {
              event.preventDefault();
              if (bindChanged && bindValid) void hub.saveConfig({ bind_addr: bind.trim() });
            }}
          >
            <input
              className="input"
              value={bind}
              onChange={(event) => setBind(event.target.value)}
              spellCheck={false}
              autoComplete="off"
              aria-label={t("settings.bind")}
              aria-invalid={bindChanged && !bindValid}
            />
            <button
              type="submit"
              className="button"
              disabled={!bindChanged || !bindValid || saving}
            >
              {t("settings.apply")}
            </button>
          </form>
          {bindChanged && !bindValid && (
            <p className="field__error" role="alert">
              {t("settings.bindInvalid")}
            </p>
          )}
        </Field>
        {status?.config_path && (
          <Field label={t("settings.configFile")} stacked>
            <code className="path">{status.config_path}</code>
          </Field>
        )}
      </section>
      </div>

      <div className="settings__column">
      <section className="card">
        <header className="card__head">
          <h2 className="card__title">{t("settings.collectors")}</h2>
          <span className="card__note">{t("settings.restartNote")}</span>
        </header>
        {toggle("enable_os_detector", t("settings.osDetector"), t("settings.osDetectorHint"))}
        {toggle("enable_otlp", t("settings.otlp"), t("settings.otlpHint"))}
        {toggle("enable_momo", t("settings.momo"), t("settings.momoHint"))}
      </section>

      <section className="card">
        <header className="card__head">
          <h2 className="card__title">{t("settings.updates")}</h2>
        </header>
        {toggle("auto_check_updates", t("settings.autoUpdate"), t("settings.autoUpdateHint"))}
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
        <UpdateBanner update={update} />
      </section>
      </div>
    </div>
  );
}
