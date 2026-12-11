// The floating mini widget (`?view=widget`): an always-on-top pill with the live cat and five readings. The
// whole pill is one control — drag it to move the window, click it to open the flyout.

import { useRef, type KeyboardEvent, type PointerEvent } from "react";

import { DASH, formatRate } from "../format";
import { useHub, useMetrics } from "../hub";
import { moodKey } from "../i18n";
import { CatFigure } from "./Cat";

/** Pointer travel, in CSS pixels, after which a press is a drag rather than a click. */
const DRAG_THRESHOLD = 4;
/** A resource this full is worth a glance. */
const HIGH_PERCENT = 90;

interface ReadingProps {
  label: string;
  value: string;
  tone?: "live" | "high";
}

function Reading({ label, value, tone }: ReadingProps) {
  return (
    <div className="widget__cell" data-tone={tone}>
      <dt className="widget__label">{label}</dt>
      <dd className="widget__value">{value}</dd>
    </div>
  );
}

function percentReading(label: string, value: number | undefined): ReadingProps {
  if (value == null) return { label, value: DASH };
  return { label, value: `${value}%`, tone: value >= HIGH_PERCENT ? "high" : undefined };
}

export function Widget() {
  const { snapshot, t, demo, toggleMain, startDrag } = useHub();
  const metrics = useMetrics();
  const press = useRef<{ x: number; y: number } | null>(null);

  // Without a running hub there is nothing to count: the cat sleeps and the readings stay blank.
  const mood = snapshot?.cat_mood ?? "sleeping";
  const readings: ReadingProps[] = [
    {
      label: "AI",
      value: snapshot ? String(snapshot.active_session_count) : DASH,
      tone: snapshot && snapshot.working_session_count > 0 ? "live" : undefined,
    },
    percentReading("CPU", metrics?.cpu_percent),
    percentReading("RAM", metrics?.ram_percent),
    percentReading("DISK", metrics?.disk_percent),
    { label: "AVG", value: formatRate(snapshot?.aggregate_measured_tps) },
  ];

  const onPointerDown = (event: PointerEvent) => {
    if (event.button === 0) press.current = { x: event.screenX, y: event.screenY };
  };
  const onPointerMove = (event: PointerEvent) => {
    const start = press.current;
    if (!start) return;
    if (Math.hypot(event.screenX - start.x, event.screenY - start.y) < DRAG_THRESHOLD) return;
    // The OS takes the pointer from here, so no `pointerup` follows and the drag never counts as a click.
    press.current = null;
    startDrag();
  };
  const onPointerUp = () => {
    if (!press.current) return;
    press.current = null;
    toggleMain();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    toggleMain();
  };

  return (
    <div className="widget-shell" data-host={demo ? "browser" : "tauri"}>
      <div
        className="widget"
        data-mood={mood}
        role="button"
        tabIndex={0}
        aria-label={`${t("widget.open")} — ${t(moodKey(mood))}`}
        title={t("widget.open")}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={() => (press.current = null)}
        onPointerLeave={() => (press.current = null)}
        onKeyDown={onKeyDown}
      >
        <div className="widget__cat" aria-hidden="true">
          {/* Keyed by mood so a new pose starts its animations from the top. */}
          <CatFigure key={mood} mood={mood} width={69} />
        </div>
        <dl className="widget__readings">
          {readings.map((reading) => (
            <Reading key={reading.label} {...reading} />
          ))}
        </dl>
      </div>
    </div>
  );
}
