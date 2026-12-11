// The TokenCat mascot: the original pixel sprite sheet (30 × 18 cells, drawn here from the @2x art), stepped
// frame by frame so it stays crisp, on a small diorama stage whose light and motion follow the cat's mood.

import { useEffect, useState } from "react";

import sheetUrl from "../assets/cat-sheet.png";
import { moodKey, type Translate } from "../i18n";
import type { CatMood } from "../types";

/** One cell of the @2x sheet, and the sheet's grid. */
const CELL = { width: 60, height: 36 };
const SHEET = { columns: 6, rows: 7 };

interface Pose {
  row: number;
  /** Frame index and how long it holds, in milliseconds. */
  steps: readonly (readonly [frame: number, hold: number])[];
}

// Rows of the sheet: 0 sit, 1 sleep, 2 walk, 3 run, 4 alert, 5 yawn, 6 content. Timings follow runner-v2.json.
const POSES: Record<CatMood, Pose> = {
  sleeping: { row: 1, steps: [[0, 1600], [1, 1600]] },
  idle: { row: 0, steps: [[0, 4200], [1, 120], [0, 2600], [1, 120], [0, 150], [1, 120]] },
  working: { row: 2, steps: [[0, 150], [1, 150], [2, 150], [3, 150]] },
  hyper: { row: 3, steps: [[0, 71], [1, 71], [2, 71], [3, 71], [4, 71], [5, 71]] },
  waiting: { row: 0, steps: [[0, 1700], [1, 120]] },
  alert: { row: 4, steps: [[0, 900], [1, 300]] },
};

function prefersReducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** The current frame of `mood`'s animation. */
function useFrame(mood: CatMood): number {
  const [step, setStep] = useState(0);
  useEffect(() => {
    setStep(0);
    if (prefersReducedMotion()) return;
    const { steps } = POSES[mood];
    let index = 0;
    let timer = 0;
    const schedule = () => {
      timer = window.setTimeout(() => {
        index = (index + 1) % steps.length;
        setStep(index);
        schedule();
      }, steps[index]?.[1] ?? 200);
    };
    schedule();
    return () => window.clearTimeout(timer);
  }, [mood]);
  const pose = POSES[mood];
  return pose.steps[step % pose.steps.length]?.[0] ?? 0;
}

/** The sprite alone. `zoom` is CSS pixels per sheet pixel and must be a whole number to stay crisp. */
export function CatSprite({ mood, zoom = 2 }: { mood: CatMood; zoom?: number }) {
  const frame = useFrame(mood);
  const pose = POSES[mood];
  return (
    <div
      className="cat-sprite"
      aria-hidden="true"
      style={{
        width: CELL.width * zoom,
        height: CELL.height * zoom,
        backgroundImage: `url(${sheetUrl})`,
        backgroundSize: `${CELL.width * SHEET.columns * zoom}px ${CELL.height * SHEET.rows * zoom}px`,
        backgroundPosition: `${-frame * CELL.width * zoom}px ${-pose.row * CELL.height * zoom}px`,
      }}
    />
  );
}

/** A pixel `z`, drawn on a whole-pixel grid. */
function PixelZ({ large }: { large?: boolean }) {
  const rows = large ? ["####", "..#.", ".#..", "####"] : ["###", "..#", "#..", "###"];
  const unit = 4;
  return (
    <svg
      width={(rows[0]?.length ?? 0) * unit}
      height={rows.length * unit}
      shapeRendering="crispEdges"
      aria-hidden="true"
    >
      {rows.flatMap((row, y) =>
        [...row].map((cell, x) =>
          cell === "#" ? (
            <rect key={`${x}-${y}`} x={x * unit} y={y * unit} width={unit} height={unit} />
          ) : null,
        ),
      )}
    </svg>
  );
}

interface CatStageProps {
  mood: CatMood;
  /** The one-line summary under the mood name. */
  line: string;
  t: Translate;
  /** Demo only: clicking the cat cycles its mood. */
  onCatClick?: () => void;
  catTitle?: string;
}

/** The mascot's stage: mood-tinted backdrop, a ground line that scrolls while the cat moves, and the status. */
export function CatStage({ mood, line, t, onCatClick, catTitle }: CatStageProps) {
  const cat = <CatSprite mood={mood} />;
  return (
    <section className="stage" data-mood={mood} aria-label={`${t(moodKey(mood))}. ${line}`}>
      <div className="stage__sky" aria-hidden="true">
        <span className="stage__star" />
        <span className="stage__star" />
        <span className="stage__star" />
        <span className="stage__star" />
        <span className="stage__streak" />
        <span className="stage__streak" />
        <span className="stage__streak" />
      </div>
      <div className="stage__ground" aria-hidden="true" />
      <div className="stage__cat">
        {onCatClick ? (
          <button type="button" className="stage__cat-button" onClick={onCatClick} title={catTitle}>
            {cat}
          </button>
        ) : (
          cat
        )}
        {mood === "sleeping" && (
          <div className="stage__zs" aria-hidden="true">
            <span className="stage__z stage__z--small">
              <PixelZ />
            </span>
            <span className="stage__z stage__z--large">
              <PixelZ large />
            </span>
          </div>
        )}
        {(mood === "waiting" || mood === "alert") && (
          <span className="stage__bubble" aria-hidden="true">
            {mood === "waiting" ? "?" : "!"}
          </span>
        )}
      </div>
      <div className="stage__status">
        <span className="stage__badge">
          <span className="stage__dot" aria-hidden="true" />
          {t(moodKey(mood))}
        </span>
        <p className="stage__line">{line}</p>
      </div>
    </section>
  );
}
