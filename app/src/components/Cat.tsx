// The TokenCat mascot: the `pixelbanana` pixel-art sprite pack (`assets/sprites/`, four coats × four sheets),
// drawn at whole-number scales so every sprite pixel covers a whole block of screen pixels. Frame stepping and
// every effect's motion live in `app.css` (`cat-*`), all of it in steps of one sprite pixel.

import { useSyncExternalStore, type CSSProperties } from "react";

import { useHub } from "../hub";
import { moodKey, type Translate } from "../i18n";
import type { CatSkin } from "../skins";
import type { CatMood } from "../types";

type SheetName = "base" | "idle" | "walk" | "run";

interface Sheet {
  file: string;
  /** One frame, in sprite pixels. */
  w: number;
  h: number;
  frames: number;
  /** Empty rows under the feet. */
  pad: number;
}

const SHEETS: Record<SheetName, Sheet> = {
  base: { file: "base", w: 48, h: 48, frames: 1, pad: 0 },
  idle: { file: "idle_sheet", w: 37, h: 51, frames: 4, pad: 1 },
  walk: { file: "walk_sheet", w: 36, h: 51, frames: 4, pad: 1 },
  run: { file: "run_sheet", w: 42, h: 50, frames: 6, pad: 1 },
};

const SPRITE_URLS = import.meta.glob<string>("../assets/sprites/*.png", {
  eager: true,
  import: "default",
  query: "?url",
});

function spriteUrl(skin: CatSkin, sheet: SheetName): string {
  const url = SPRITE_URLS[`../assets/sprites/${skin}_${SHEETS[sheet].file}.png`];
  if (!url) throw new Error(`missing sprite: ${skin} ${sheet}`);
  return url;
}

/** The figure's canvas, in sprite pixels. Every mood draws on the same one, feet on the ground line. */
const CANVAS_W = 68;
const CANVAS_H = 56;
const GROUND = 52;

interface Pose {
  sheet: SheetName;
  /** Milliseconds a frame is held. */
  ms: number;
  /** Where the frame's left edge sits on the canvas. */
  x: number;
}

const POSES: Record<CatMood, Pose> = {
  hyper: { sheet: "run", ms: 90, x: 22 },
  working: { sheet: "walk", ms: 140, x: 18 },
  idle: { sheet: "idle", ms: 380, x: 18 },
  waiting: { sheet: "base", ms: 0, x: 8 },
  sleeping: { sheet: "idle", ms: 650, x: 18 },
  alert: { sheet: "base", ms: 0, x: 8 },
};

function subscribeToResize(onChange: () => void): () => void {
  window.addEventListener("resize", onChange);
  return () => window.removeEventListener("resize", onChange);
}

/**
 * The CSS length of one sprite pixel at a nominal scale. On a fractional display scale (125 %, 150 %) a sprite
 * pixel of `scale` CSS pixels would cover an uneven number of screen pixels, so it is rounded down to a whole
 * number of them: slightly smaller, never smeared.
 */
function useSpritePixel(scale: number): string {
  const dpr = useSyncExternalStore(subscribeToResize, () => window.devicePixelRatio || 1);
  const device = Math.floor(scale * dpr + 0.001);
  return `${device >= 1 ? device / dpr : scale}px`;
}

type Vars = CSSProperties & Record<`--${string}`, string | number>;

const INK = "#2b1b2e";

interface PixelsProps {
  /** Rows of one character per sprite pixel; `.` is empty, anything else a key of `colors`. */
  art: readonly string[];
  colors: Record<string, string>;
  x: number;
  y: number;
  className?: string;
}

/** A small pixel drawing placed on the figure's canvas. */
function Pixels({ art, colors, x, y, className }: PixelsProps) {
  const w = art[0]?.length ?? 0;
  const h = art.length;
  const rects: { x: number; y: number; w: number; fill: string }[] = [];
  art.forEach((row, rowIndex) => {
    for (let start = 0; start < row.length; ) {
      const key = row[start] ?? ".";
      let end = start + 1;
      while (end < row.length && row[end] === key) end += 1;
      const fill = colors[key];
      if (fill) rects.push({ x: start, y: rowIndex, w: end - start, fill });
      start = end;
    }
  });
  const style: Vars = { "--x": x, "--y": y, "--w": w, "--h": h };
  return (
    <svg
      className={className ? `cat__px ${className}` : "cat__px"}
      style={style}
      viewBox={`0 0 ${w} ${h}`}
      preserveAspectRatio="none"
      shapeRendering="crispEdges"
    >
      {rects.map((rect) => (
        <rect key={`${rect.x}-${rect.y}`} x={rect.x} y={rect.y} width={rect.w} height={1} fill={rect.fill} />
      ))}
    </svg>
  );
}

const DOT = ["##", "##"];
const SPARK = ["..#..", "..#..", "##o##", "..#..", "..#.."];
const SPARK_SMALL = [".#.", "#o#", ".#."];
const GOLD = { "#": "#ffd866", o: "#fff6c9" };
const CYAN = { "#": "#7fe9ff", o: "#ffffff" };

function HyperEffects() {
  return (
    <>
      <Pixels className="cat-streak cat-streak--1" art={["############"]} colors={CYAN} x={6} y={21} />
      <Pixels className="cat-streak cat-streak--2" art={["################"]} colors={GOLD} x={3} y={31} />
      <Pixels className="cat-streak cat-streak--3" art={["#########"]} colors={{ "#": "#ffffff" }} x={9} y={41} />
      <Pixels className="cat-spark cat-spark--1" art={SPARK} colors={GOLD} x={11} y={11} />
      <Pixels className="cat-spark cat-spark--2" art={SPARK_SMALL} colors={GOLD} x={17} y={35} />
      <Pixels className="cat-spark cat-spark--3" art={SPARK_SMALL} colors={GOLD} x={4} y={25} />
    </>
  );
}

function WorkingEffects() {
  return (
    <>
      <Pixels className="cat-dust cat-dust--1" art={DOT} colors={{ "#": "#e6e9ff" }} x={15} y={49} />
      <Pixels className="cat-dust cat-dust--2" art={["#"]} colors={{ "#": "#e6e9ff" }} x={12} y={47} />
      <Pixels className="cat-dust cat-dust--3" art={DOT} colors={{ "#": "#c9cff6" }} x={9} y={50} />
      <Pixels className="cat-mote cat-mote--1" art={DOT} colors={{ "#": "#6df0ae" }} x={13} y={18} />
      <Pixels className="cat-mote cat-mote--2" art={["#"]} colors={{ "#": "#7fe9ff" }} x={8} y={27} />
      <Pixels className="cat-mote cat-mote--3" art={["#"]} colors={{ "#": "#ffe08a" }} x={17} y={9} />
    </>
  );
}

const BUBBLE = [
  "..############..",
  ".#wwwwwwwwwwww#.",
  "#wwwwwwwwwwwwww#",
  "#wwwwwwwwwwwwww#",
  "#wwwwwwwwwwwwww#",
  "#wwwwwwwwwwwwww#",
  "#wwwwwwwwwwwwww#",
  ".#wwwwwwwwwwww#.",
  "..#ww#########..",
  "..#w#...........",
  "..##............",
];

function WaitingEffects() {
  const amber = { "#": "#f5a524" };
  return (
    <div className="cat-wait">
      <Pixels art={BUBBLE} colors={{ "#": INK, w: "#ffffff" }} x={50} y={6} />
      <Pixels className="cat-wait__dot" art={DOT} colors={amber} x={53} y={9} />
      <Pixels className="cat-wait__dot" art={DOT} colors={amber} x={57} y={9} />
      <Pixels className="cat-wait__dot" art={DOT} colors={amber} x={61} y={9} />
    </div>
  );
}

const BANG = [
  ".####.",
  "#rhrr#",
  "#rhrr#",
  "#rhrr#",
  "#rrrr#",
  "#rrrr#",
  ".#rr#.",
  ".#rr#.",
  ".#rr#.",
  "..##..",
  "..##..",
  ".#rr#.",
  ".#rr#.",
  "..##..",
];

function AlertEffects() {
  const amber = { "#": "#ffc24d" };
  return (
    <div className="cat-alarm">
      <Pixels art={BANG} colors={{ "#": INK, r: "#ff5d5d", h: "#ffc9c2" }} x={53} y={5} />
      <Pixels art={["#.", "#.", ".#"]} colors={amber} x={49} y={6} />
      <Pixels art={[".#", "#.", "#."]} colors={amber} x={61} y={6} />
      <Pixels art={["##"]} colors={amber} x={62} y={13} />
    </div>
  );
}

function SleepingEffects() {
  const z = { "#": "#e3e7ff" };
  return (
    <>
      <Pixels className="cat-z cat-z--1" art={["###", ".#.", "###"]} colors={z} x={50} y={20} />
      <Pixels className="cat-z cat-z--2" art={["####", "..#.", ".#..", "####"]} colors={z} x={54} y={13} />
      <Pixels className="cat-z cat-z--3" art={["#####", "...#.", "..#..", ".#...", "#####"]} colors={z} x={60} y={5} />
    </>
  );
}

function effects(mood: CatMood) {
  switch (mood) {
    case "hyper":
      return <HyperEffects />;
    case "working":
      return <WorkingEffects />;
    case "waiting":
      return <WaitingEffects />;
    case "alert":
      return <AlertEffects />;
    case "sleeping":
      return <SleepingEffects />;
    default:
      return null;
  }
}

interface CatFigureProps {
  mood: CatMood;
  /** Defaults to the coat chosen in Settings. */
  skin?: CatSkin;
  /** CSS pixels per sprite pixel: a whole number. */
  scale?: number;
}

/** The mascot in a mood, with that mood's effects, on a 68 × 56 sprite-pixel canvas whose ground is row 52. */
export function CatFigure({ mood, skin, scale = 2 }: CatFigureProps) {
  const chosen = useHub().skin;
  const px = useSpritePixel(scale);
  const pose = POSES[mood];
  const sheet = SHEETS[pose.sheet];
  const figure: Vars = { "--px": px, "--w": CANVAS_W, "--h": CANVAS_H };
  const sprite: Vars = {
    "--x": pose.x,
    "--y": GROUND + sheet.pad - sheet.h,
    "--w": sheet.w,
    "--h": sheet.h,
    "--frames": sheet.frames,
    "--ms": `${pose.ms}ms`,
    backgroundImage: `url("${spriteUrl(skin ?? chosen, pose.sheet)}")`,
  };
  return (
    <div className="cat" data-mood={mood} style={figure} aria-hidden="true">
      <span className="cat__shadow" />
      <div className="cat__body">
        <span className={sheet.frames > 1 ? "cat__sprite cat__sprite--stepped" : "cat__sprite"} style={sprite} />
      </div>
      {effects(mood)}
    </div>
  );
}

interface CatPortraitProps {
  skin: CatSkin;
  scale?: number;
}

/** A coat's standing sprite on its own, 48 × 48 sprite pixels. */
export function CatPortrait({ skin, scale = 2 }: CatPortraitProps) {
  const style: Vars = {
    "--px": useSpritePixel(scale),
    "--w": SHEETS.base.w,
    "--h": SHEETS.base.h,
    backgroundImage: `url("${spriteUrl(skin, "base")}")`,
  };
  return <span className="cat-portrait" style={style} aria-hidden="true" />;
}

/** The head of the standing sprite, as a rectangle of its frame. */
const FACE = { x: 12, y: 0, w: 28, h: 23 };

/** The brand mark: the face of the chosen coat, cropped from its standing sprite. */
export function CatMark({ scale = 1 }: { scale?: number }) {
  const style: Vars = {
    "--px": useSpritePixel(scale),
    "--w": FACE.w,
    "--h": FACE.h,
    "--crop-x": FACE.x,
    "--crop-y": FACE.y,
    "--sheet-w": SHEETS.base.w,
    "--sheet-h": SHEETS.base.h,
    backgroundImage: `url("${spriteUrl(useHub().skin, "base")}")`,
  };
  return <span className="cat-mark" style={style} aria-hidden="true" />;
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

/** The mascot's stage: a mood-tinted sky, a floor whose track scrolls while the cat runs, and the status. */
export function CatStage({ mood, line, t, onCatClick, catTitle }: CatStageProps) {
  // Keyed by mood so a new pose starts its animations from the top.
  const cat = <CatFigure key={mood} mood={mood} />;
  return (
    <section className="stage" data-mood={mood} aria-label={`${t(moodKey(mood))}. ${line}`}>
      <div className="stage__sky" aria-hidden="true">
        <span className="stage__star" />
        <span className="stage__star" />
        <span className="stage__star" />
        <span className="stage__star" />
        <span className="stage__star" />
      </div>
      <div className="stage__floor" aria-hidden="true">
        <span className="stage__track" />
      </div>
      <div className="stage__cat">
        {onCatClick ? (
          <button type="button" className="stage__cat-button" onClick={onCatClick} title={catTitle}>
            {cat}
          </button>
        ) : (
          cat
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
