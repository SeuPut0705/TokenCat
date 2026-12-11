// The window's title bar in both modes: brand, quick toggles and (in the dashboard) tabs and window controls.
// It is also the drag handle of the undecorated window.

import headUrl from "../assets/cat-head.png";
import { useHub, type DashboardTab } from "../hub";
import type { Language } from "../types";
import { CloseIcon, CollapseIcon, ExpandIcon, MinimizeIcon, MoonIcon, SunIcon } from "./Icons";
import { Segmented } from "./Shared";

const LANGUAGES = [
  { value: "ko", label: "KO", title: "한국어" },
  { value: "en", label: "EN", title: "English" },
] as const;

export function TopBar() {
  const hub = useHub();
  const { t, mode, tab, theme, demo, status } = hub;
  const dashboard = mode === "dashboard";
  const tabs: { value: DashboardTab; label: string }[] = [
    { value: "dashboard", label: t("app.dashboard") },
    { value: "settings", label: t("app.settings") },
  ];
  return (
    <header className="topbar" data-tauri-drag-region>
      <div className="brand" data-tauri-drag-region>
        <img className="brand__head" src={headUrl} alt="" width={24} height={22} />
        <span className="brand__name">TokenCat</span>
        {dashboard && status && <span className="brand__version">v{status.app_version}</span>}
        {demo && (
          <span className="brand__demo" title={t("app.demoHint")}>
            {t("app.demo")}
          </span>
        )}
      </div>
      {dashboard && (
        <nav className="tabs" aria-label="TokenCat">
          {tabs.map((item) => (
            <button
              key={item.value}
              type="button"
              className="tabs__item"
              aria-current={tab === item.value ? "page" : undefined}
              onClick={() => hub.setTab(item.value)}
            >
              {item.label}
            </button>
          ))}
        </nav>
      )}
      <div className="topbar__actions">
        <Segmented<Language>
          size="small"
          label={t("app.language")}
          value={hub.language}
          options={LANGUAGES}
          onChange={(language) => void hub.saveConfig({ language }, { quiet: true })}
        />
        <button
          type="button"
          className="icon-button"
          onClick={() => hub.setTheme(theme === "dark" ? "light" : "dark")}
          aria-label={t(theme === "dark" ? "app.theme.toLight" : "app.theme.toDark")}
          title={t(theme === "dark" ? "app.theme.toLight" : "app.theme.toDark")}
        >
          {theme === "dark" ? <SunIcon /> : <MoonIcon />}
        </button>
        <button
          type="button"
          className="icon-button"
          onClick={() => hub.openMode(dashboard ? "flyout" : "dashboard")}
          aria-label={t(dashboard ? "app.collapse" : "app.expand")}
          title={t(dashboard ? "app.collapse" : "app.expand")}
        >
          {dashboard ? <CollapseIcon /> : <ExpandIcon />}
        </button>
        {dashboard && (
          <>
            <span className="topbar__divider" aria-hidden="true" />
            <button
              type="button"
              className="icon-button"
              onClick={hub.minimize}
              aria-label={t("app.minimize")}
              title={t("app.minimize")}
            >
              <MinimizeIcon />
            </button>
            <button
              type="button"
              className="icon-button icon-button--close"
              onClick={hub.hide}
              aria-label={t("app.hide")}
              title={t("app.hide")}
            >
              <CloseIcon />
            </button>
          </>
        )}
      </div>
    </header>
  );
}
