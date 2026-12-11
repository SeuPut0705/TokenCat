// Pieces both the flyout and the dashboard use: hero telemetry, the update banner, the hub-down notice, the
// one-line detection status and small controls.

import type { ReactNode } from "react";

import { DASH, formatCost, formatTokens, formatTps, releaseSummary, versionLabel } from "../format";
import { useHub } from "../hub";
import type { CollectorHealth, HubSnapshot, HubStatus, UpdateInfo } from "../types";
import { AlertIcon, ArrowUpIcon } from "./Icons";

/** The four hero numbers. Speed and cost show a dash when the hub has no real value for them. */
export function Stats({ snapshot }: { snapshot: HubSnapshot }) {
  const { t } = useHub();
  const tps = snapshot.aggregate_measured_tps;
  const cost = snapshot.total_cost_usd_today;
  return (
    <dl className="stats">
      <div className="stat">
        <dt className="eyebrow">{t("stat.active")}</dt>
        <dd className="stat__value">{snapshot.active_session_count}</dd>
        <dd className="stat__hint">
          {t("stat.activeHint", { n: snapshot.working_session_count })}
        </dd>
      </div>
      <div className="stat">
        <dt className="eyebrow">{t("stat.tokens")}</dt>
        <dd className="stat__value">{formatTokens(snapshot.total_tokens_today)}</dd>
        <dd className="stat__hint">{t("stat.tokensHint")}</dd>
      </div>
      <div className="stat" data-live={tps != null || undefined}>
        <dt className="eyebrow">{t("stat.speed")}</dt>
        <dd className="stat__value" data-none={tps == null || undefined}>
          {tps == null ? DASH : formatTps(tps)}
          {tps != null && <span className="stat__unit">tok/s</span>}
        </dd>
        <dd className="stat__hint">{t(tps == null ? "stat.speedNone" : "stat.speedHint")}</dd>
      </div>
      <div className="stat">
        <dt className="eyebrow">{t("stat.cost")}</dt>
        <dd className="stat__value" data-none={cost == null || undefined}>
          {formatCost(cost)}
        </dd>
        <dd className="stat__hint">{t(cost == null ? "stat.costNone" : "stat.costHint")}</dd>
      </div>
    </dl>
  );
}

/** One-click update: version jump, the release's first line and the button that installs and restarts. */
export function UpdateBanner({ update }: { update: UpdateInfo | null }) {
  const { t, updateStage, applyUpdate } = useHub();
  if (!update?.update_available) return null;
  const summary = releaseSummary(update.release_notes);
  const busyLabel = updateStage ? t(`update.${updateStage}`) : null;
  return (
    <section className="update" aria-live="polite">
      <span className="update__icon" aria-hidden="true">
        <ArrowUpIcon size={14} />
      </span>
      <div className="update__text">
        <p className="update__jump">
          <span>{versionLabel(update.current_version)}</span>
          <span className="update__arrow" aria-hidden="true">
            →
          </span>
          <strong>{versionLabel(update.latest_version)}</strong>
        </p>
        <p className="update__summary">
          {summary ?? t("update.available", { version: versionLabel(update.latest_version) })}
        </p>
      </div>
      <button
        type="button"
        className="button button--primary"
        onClick={applyUpdate}
        disabled={updateStage != null}
      >
        {busyLabel ?? t("update.apply")}
      </button>
    </section>
  );
}

/** Shown instead of data while the hub is starting or when it could not start. */
export function HubDown({ status }: { status: HubStatus | null }) {
  const { t } = useHub();
  if (!status?.error) {
    return (
      <div className="hub-down">
        <p className="hub-down__title">{t("hub.starting")}</p>
      </div>
    );
  }
  return (
    <div className="hub-down" role="alert">
      <span className="hub-down__icon" aria-hidden="true">
        <AlertIcon size={18} />
      </span>
      <p className="hub-down__title">{t("hub.down")}</p>
      <p className="hub-down__error">{status.error}</p>
      <p className="hub-down__hint">{t("hub.downHint")}</p>
    </div>
  );
}

export function collectorStatus(collector: CollectorHealth): "off" | "ok" | "bad" {
  if (!collector.enabled) return "off";
  return collector.healthy ? "ok" : "bad";
}

/**
 * Detection in one line. Everything is collected automatically, so all a person needs to know is whether it
 * is running; the collectors behind it are named only in the tooltip.
 */
export function AutoStatus({ collectors }: { collectors: CollectorHealth[] }) {
  const { t } = useHub();
  const running = collectors.filter((collector) => collectorStatus(collector) !== "off");
  const failing = running.filter((collector) => collectorStatus(collector) === "bad");
  const status = running.length === 0 ? "off" : failing.length > 0 ? "bad" : "ok";
  const text =
    status === "off" ? t("auto.starting") : status === "bad" ? t("auto.bad") : t("auto.ok");
  const names = (failing.length > 0 ? failing : running).map((collector) => collector.name).join(" · ");
  return (
    <p className="auto" data-status={status} title={names || undefined}>
      <span className="pill__dot" aria-hidden="true" />
      {text}
    </p>
  );
}

interface SegmentedProps<T extends string> {
  value: T;
  options: readonly { value: T; label: ReactNode; title?: string }[];
  onChange(value: T): void;
  label: string;
  size?: "small" | "medium";
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
  size = "medium",
}: SegmentedProps<T>) {
  return (
    <div className="segmented" data-size={size} role="radiogroup" aria-label={label}>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={option.value === value}
          title={option.title}
          className="segmented__item"
          onClick={() => option.value !== value && onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

interface ToggleProps {
  checked: boolean;
  onChange(next: boolean): void;
  label: string;
  disabled?: boolean;
}

export function Toggle({ checked, onChange, label, disabled }: ToggleProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      className="toggle"
      disabled={disabled}
      onClick={() => onChange(!checked)}
    >
      <span className="toggle__knob" />
    </button>
  );
}
