// The TokenCat mascot: a vector character drawn in code, so it stays sharp at any pixel density. Each mood has
// its own pose (sit, curl, trot, sprint) and face; the motion itself lives in `app.css` (`cat-*` classes).

import { useId, type ReactNode } from "react";

import { moodKey, type Translate } from "../i18n";
import type { CatMood } from "../types";

const INK = "#1d2147";
const PINK = "#ff9fb8";
const COLLAR = "#3f5cf2";
/** Half the outline's width, in drawing units (1 unit = 1 CSS pixel at the stage's size). */
const OUTLINE = 2.3;
/** Fur of the legs on the far side of the body. */
const FAR_FUR = "#cdd2f3";

/** A piece of a silhouette: a closed blob, or (with `w`) a round-capped tube such as a leg or the tail. */
interface Shape {
  d: string;
  w?: number;
  /** Overrides the fur paint. */
  fill?: string;
  /** `false` keeps the piece out of the outline pass (inner ears). */
  ink?: boolean;
  cls?: string;
  /** `transform-origin` in drawing units, for the piece's animation. */
  origin?: string;
}

/**
 * Draws shapes as one silhouette: every piece first in ink, a little fatter, then every piece again in fur.
 * Overlapping pieces therefore share a single clean outline, even while they move.
 */
function Silhouette({ shapes, fur }: { shapes: readonly Shape[]; fur: string }) {
  const pass = (ink: boolean) =>
    shapes.map((shape, index) => {
      if (ink && shape.ink === false) return null;
      const tube = shape.w != null;
      const paint = ink ? INK : (shape.fill ?? fur);
      return (
        <path
          key={`${ink ? "ink" : "fur"}-${index}`}
          d={shape.d}
          className={shape.cls}
          style={shape.origin ? { transformOrigin: shape.origin } : undefined}
          fill={tube ? "none" : paint}
          stroke={tube || ink ? paint : "none"}
          strokeWidth={tube ? (shape.w ?? 0) + (ink ? OUTLINE * 2 : 0) : OUTLINE * 2}
        />
      );
    });
  return (
    <g strokeLinecap="round" strokeLinejoin="round">
      {pass(true)}
      {pass(false)}
    </g>
  );
}

type Eyes = "open" | "curious" | "wide" | "closed" | "keen";
type Mouth = "smile" | "open" | "gasp" | "doze";
type Ears = "rest" | "twitch" | "back" | "perk";

const HEAD = "M -27 1 C -27 -15 -16 -23 0 -23 C 16 -23 27 -15 27 1 C 27 15 15 22 0 22 C -15 22 -27 15 -27 1 Z";
const EAR_L = "M -25 -6 C -28 -17 -27 -28 -24 -33 C -23 -35.5 -20.5 -36 -18.5 -34.5 C -12 -30 -7 -26 -3 -20 Z";
const EAR_R = "M 25 -6 C 28 -17 27 -28 24 -33 C 23 -35.5 20.5 -36 18.5 -34.5 C 12 -30 7 -26 3 -20 Z";
const INNER_L = "M -22.4 -12 C -23.6 -19 -23.2 -25 -21.8 -29 C -17 -26 -13 -22.6 -10 -19 Z";
const INNER_R = "M 22.4 -12 C 23.6 -19 23.2 -25 21.8 -29 C 17 -26 13 -22.6 10 -19 Z";

function Eye({ cx, kind, paint }: { cx: number; kind: Eyes; paint: string }) {
  const side = cx < 0 ? -1 : 1;
  if (kind === "closed") {
    return (
      <path
        d={`M ${cx - 4.6} 2.4 Q ${cx} 7 ${cx + 4.6} 2.4`}
        fill="none"
        stroke={INK}
        strokeWidth={2.1}
        strokeLinecap="round"
      />
    );
  }
  if (kind === "wide") {
    return (
      <g>
        <circle cx={cx} cy={1.6} r={6.2} fill="#fff" stroke={INK} strokeWidth={1.9} />
        <ellipse cx={cx} cy={2} rx={2.3} ry={3.1} fill={INK} />
        <circle cx={cx - 0.9} cy={0.6} r={0.9} fill="#fff" />
      </g>
    );
  }
  const big = kind === "curious";
  const rx = big ? 5.3 : 4.7;
  const ry = big ? 6.4 : 5.7;
  return (
    <g className="cat-blink" style={{ transformOrigin: `${cx}px 2.4px` }}>
      <ellipse cx={cx} cy={2} rx={rx} ry={ry} fill={paint} />
      {kind === "keen" ? (
        <>
          {/* A slanted lid and a four-point sparkle: the look of a cat that means it. */}
          <path
            d={`M ${cx - side * 7} -7 L ${cx + side * 7} -7 L ${cx + side * 7} -4.6 L ${cx - side * 7} -1 Z`}
            fill="#fff"
          />
          <path
            d={`M ${cx + side * 6.4} -4.4 L ${cx - side * 6} -1.2`}
            stroke={INK}
            strokeWidth={2}
            strokeLinecap="round"
          />
          <path
            className="cat-glint"
            style={{ transformOrigin: `${cx - 1.2}px 1.6px` }}
            d={`M ${cx - 1.2} -1.4 Q ${cx - 0.8} 1.2 ${cx + 1.8} 1.6 Q ${cx - 0.8} 2 ${cx - 1.2} 4.6 Q ${cx - 1.6} 2 ${cx - 4.2} 1.6 Q ${cx - 1.6} 1.2 ${cx - 1.2} -1.4 Z`}
            fill="#fff"
          />
        </>
      ) : (
        <circle cx={cx - 1.5} cy={-0.3} r={big ? 2.2 : 1.9} fill="#fff" />
      )}
      <circle cx={cx + 1.7} cy={5} r={big ? 1.1 : 0.9} fill="#fff" opacity={0.85} />
    </g>
  );
}

interface HeadProps {
  x: number;
  y: number;
  /** Degrees; the head turns about its chin. */
  tilt?: number;
  /** How far the face sits off-centre, for a three-quarter view. */
  look?: number;
  eyes: Eyes;
  mouth: Mouth;
  ears?: Ears;
  /** Animation class of the whole head. */
  cls?: string;
  paints: Paints;
}

function Head({ x, y, tilt = 0, look = 0, eyes, mouth, ears = "rest", cls, paints }: HeadProps) {
  const earClass = (side: "l" | "r") => (ears === "rest" ? undefined : `cat-ear cat-ear--${ears}-${side}`);
  return (
    <g transform={`translate(${x} ${y}) rotate(${tilt} 0 20)`}>
      <g className={cls} style={{ transformOrigin: "0px 20px" }}>
        <Silhouette
          fur={paints.fur}
          shapes={[
            { d: EAR_L, cls: earClass("l"), origin: "-14px -14px" },
            { d: EAR_R, cls: earClass("r"), origin: "14px -14px" },
            { d: INNER_L, ink: false, fill: paints.ear, cls: earClass("l"), origin: "-14px -14px" },
            { d: INNER_R, ink: false, fill: paints.ear, cls: earClass("r"), origin: "14px -14px" },
            { d: HEAD },
          ]}
        />
        <g clipPath={`url(#${paints.headClip})`}>
          <g transform={`translate(${look} 0)`}>
            <ellipse cx={-18.5} cy={9.6} rx={4.6} ry={3} fill={PINK} opacity={0.5} />
            <ellipse cx={18.5} cy={9.6} rx={4.6} ry={3} fill={PINK} opacity={0.5} />
            <Eye cx={-11} kind={eyes} paint={paints.eye} />
            <Eye cx={11} kind={eyes} paint={paints.eye} />
            <path d="M -2.3 6.5 Q 0 5.7 2.3 6.5 Q 1.5 9.1 0 9.3 Q -1.5 9.1 -2.3 6.5 Z" fill="#f4809f" />
            {mouth === "smile" && (
              <path
                d="M -4.6 10.6 Q -2.3 13.6 0 10.8 Q 2.3 13.6 4.6 10.6"
                fill="none"
                stroke={INK}
                strokeWidth={1.7}
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            )}
            {mouth === "doze" && (
              <path
                d="M -3.4 11 Q -1.7 13 0 11.1 Q 1.7 13 3.4 11"
                fill="none"
                stroke={INK}
                strokeWidth={1.6}
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            )}
            {mouth === "open" && (
              <g strokeLinejoin="round">
                <path
                  d="M -4.4 10.6 Q 0 9.6 4.4 10.6 Q 4 16.4 0 16.4 Q -4 16.4 -4.4 10.6 Z"
                  fill="#7c2748"
                  stroke={INK}
                  strokeWidth={1.6}
                />
                <path d="M -2.6 14.6 Q 0 12.6 2.6 14.6 Q 1.6 15.9 0 15.9 Q -1.6 15.9 -2.6 14.6 Z" fill="#ff8fa9" />
              </g>
            )}
            {mouth === "gasp" && (
              <ellipse cx={0} cy={13} rx={2.1} ry={2.7} fill="#7c2748" stroke={INK} strokeWidth={1.5} />
            )}
          </g>
        </g>
        <g stroke={INK} strokeWidth={1.3} strokeLinecap="round" opacity={0.55}>
          <path d="M 27.5 5.4 L 33.4 4" />
          <path d="M 27.4 9.6 L 33 10.6" />
          <path d="M -27.5 5.4 L -33.4 4" />
          <path d="M -27.4 9.6 L -33 10.6" />
        </g>
      </g>
    </g>
  );
}

/** The royal-blue collar (a short arc under the chin) and its glowing token. */
function Collar({ d, x, y, paints }: { d: string; x: number; y: number; paints: Paints }) {
  return (
    <>
      <g fill="none" strokeLinecap="round">
        <path d={d} stroke={INK} strokeWidth={4.4 + OUTLINE * 2} />
        <path d={d} stroke={COLLAR} strokeWidth={4.4} />
        <path d={d} stroke="#8ea2ff" strokeWidth={1.2} transform="translate(0 -1.1)" opacity={0.8} />
      </g>
      <g className="cat-token" style={{ transformOrigin: `${x}px ${y - 5}px` }}>
        <circle className="cat-token__glow" cx={x} cy={y} r={10} fill={`url(#${paints.glow})`} />
        <circle cx={x} cy={y} r={4.7} fill={`url(#${paints.coin})`} stroke={INK} strokeWidth={1.9} />
        <circle cx={x} cy={y} r={2.5} fill="none" stroke="#fff6c9" strokeWidth={0.9} opacity={0.9} />
        <circle cx={x - 1.5} cy={y - 1.7} r={0.9} fill="#fff" opacity={0.9} />
      </g>
    </>
  );
}

/** A four-point sparkle centred on the origin. */
const SPARK = "M 0 -4 Q 0.5 -0.5 4 0 Q 0.5 0.5 0 4 Q -0.5 0.5 -4 0 Q -0.5 -0.5 0 -4 Z";

/** Gradients and clips of one figure. The first three are ready-made paints; the rest are element ids. */
interface Paints {
  fur: string;
  eye: string;
  ear: string;
  coin: string;
  glow: string;
  trailCyan: string;
  trailGold: string;
  headClip: string;
}

function Shadow({ cx, rx, cls }: { cx: number; rx: number; cls?: string }) {
  return (
    <ellipse
      className={cls}
      style={{ transformOrigin: `${cx}px 91px` }}
      cx={cx}
      cy={91}
      rx={rx}
      ry={3.4}
      fill="#080a26"
      opacity={0.32}
    />
  );
}

/** Idle, waiting and alert share the sitting pose; the face, ears and tail tell them apart. */
function Sitting({ mood, paints }: { mood: "idle" | "waiting" | "alert"; paints: Paints }) {
  const alert = mood === "alert";
  const waiting = mood === "waiting";
  return (
    <>
      <Shadow cx={73} rx={30} />
      <g className={alert ? "cat-startle" : undefined} style={{ transformOrigin: "72px 90px" }}>
        <Silhouette
          fur={paints.fur}
          shapes={[
            alert
              ? { d: "M 92 83 C 104 84 111 73 108 54", w: 10.5, cls: "cat-tail cat-tail--bristle", origin: "92px 83px" }
              : {
                  d: "M 92 84 C 108 86 117 75 111 63 C 109 58 111 53 115 51",
                  w: 7.5,
                  cls: "cat-tail cat-tail--curl",
                  origin: "92px 84px",
                },
          ]}
        />
        <g className="cat-breathe" style={{ transformOrigin: "72px 90px" }}>
          <Silhouette
            fur={paints.fur}
            shapes={[{ d: "M 58 60 C 49 70 46 82 49.5 87.5 C 51 90.4 93 90.4 94.5 87.5 C 98 82 95 70 86 60 Z" }]}
          />
          <g fill={paints.fur} stroke={INK} strokeWidth={2.1} strokeLinecap="round" strokeLinejoin="round">
            <path d="M 60.5 77 L 60.5 86.4 C 60.5 90.4 71.2 90.4 71.2 86.4 L 71.2 80" />
            <path d="M 72.8 80 L 72.8 86.4 C 72.8 90.4 83.5 90.4 83.5 86.4 L 83.5 77" />
          </g>
          <g stroke={INK} strokeWidth={1.2} strokeLinecap="round" opacity={0.5}>
            <path d="M 64.2 87.4 L 64.2 89" />
            <path d="M 67.5 87.4 L 67.5 89" />
            <path d="M 76.5 87.4 L 76.5 89" />
            <path d="M 79.8 87.4 L 79.8 89" />
          </g>
          <Collar d="M 56.5 63 Q 72 76 87.5 63" x={72} y={74.6} paints={paints} />
        </g>
        <Head
          x={72}
          y={44}
          tilt={waiting ? -7 : 0}
          eyes={alert ? "wide" : waiting ? "curious" : "open"}
          mouth={alert ? "gasp" : "smile"}
          ears={alert ? "perk" : waiting ? "twitch" : "rest"}
          cls={waiting ? "cat-head cat-head--tilt" : "cat-head cat-head--nod"}
          paints={paints}
        />
      </g>
      {waiting && (
        <g className="cat-wait">
          <circle cx={103.5} cy={27.5} r={1.9} fill="#fff" stroke={INK} strokeWidth={1.4} />
          <rect x={106} y={7} width={31} height={17} rx={8.5} fill="#fff" stroke={INK} strokeWidth={2} />
          <circle className="cat-wait__dot" cx={114.5} cy={15.5} r={2.3} fill="#f5a524" />
          <circle className="cat-wait__dot" cx={121.5} cy={15.5} r={2.3} fill="#f5a524" />
          <circle className="cat-wait__dot" cx={128.5} cy={15.5} r={2.3} fill="#f5a524" />
        </g>
      )}
      {alert && (
        <g className="cat-alarm" style={{ transformOrigin: "118px 24px" }}>
          <g stroke="#ffc24d" strokeWidth={2.4} strokeLinecap="round">
            <path d="M 107 14 L 103.4 9.6" />
            <path d="M 129.6 13.6 L 133.4 9.4" />
            <path d="M 132.4 27 L 137.6 28.6" />
            <path d="M 36 22 L 31 18.6" />
            <path d="M 34 33 L 28.4 33" />
          </g>
          <Silhouette
            fur="#ff6b6b"
            shapes={[
              { d: "M 114.6 9.4 C 114.6 6.2 122.4 6.2 122.4 9.4 L 120.9 23 C 120.7 25.4 116.3 25.4 116.1 23 Z" },
              { d: "M 118.5 31.4 L 118.5 31.5", w: 5.4 },
            ]}
          />
          <path d="M 117 10.4 L 117.6 16" stroke="#ffd0c9" strokeWidth={1.3} strokeLinecap="round" />
        </g>
      )}
    </>
  );
}

/** Curled up asleep, tail tucked along the front. */
function Sleeping({ paints }: { paints: Paints }) {
  return (
    <>
      <Shadow cx={76} rx={45} />
      <g className="cat-slumber" style={{ transformOrigin: "80px 90px" }}>
        <Silhouette
          fur={paints.fur}
          shapes={[
            {
              d: "M 46 90 C 40 90 38 84 40 78 C 44 64 62 56 82 56 C 104 56 119 68 119 80 C 119 87 114 90 108 90 Z",
            },
          ]}
        />
        <path
          d="M 96 64 C 104 68 108 74 108 80"
          fill="none"
          stroke="#c9cff2"
          strokeWidth={1.6}
          strokeLinecap="round"
          opacity={0.7}
        />
      </g>
      <Silhouette fur={paints.fur} shapes={[{ d: "M 113.5 80 C 114 88 103 87 95 86.6 C 90 86.3 86 86.2 81 85.4", w: 7.2 }]} />
      <g className="cat-head cat-head--doze" style={{ transformOrigin: "56px 90px" }}>
        <Collar d="M 74 52 C 86 60 88 74 83.5 85" x={86.5} y={78.5} paints={paints} />
        <Head x={56} y={68.4} tilt={-9} eyes="closed" mouth="doze" paints={paints} />
      </g>
      <g fill="none" stroke="#e3e7ff" strokeLinecap="round" strokeLinejoin="round">
        <path className="cat-z cat-z--1" d="M 90 42 h 5 l -5 6 h 5" strokeWidth={2} />
        <path className="cat-z cat-z--2" d="M 99 28 h 7 l -7 8.4 h 7" strokeWidth={2.3} />
        <path className="cat-z cat-z--3" d="M 111 11 h 9 l -9 11 h 9" strokeWidth={2.6} />
      </g>
    </>
  );
}

/** The side-on runner: a brisk trot while working, a flat-out gallop when hyper. */
function Running({ sprint, paints }: { sprint: boolean; paints: Paints }) {
  const gait = sprint ? "gallop" : "trot";
  const leg = (x: number, y: number, role: string, far = false): Shape => ({
    d: `M ${x} ${y} L ${x} ${sprint ? 85.6 : 86}`,
    w: 7.4,
    cls: `cat-leg cat-leg--${gait}-${role}`,
    origin: `${x}px ${y}px`,
    fill: far ? FAR_FUR : undefined,
  });
  const body = sprint
    ? "M 28 62 C 28 53 36 48.6 48 48.6 L 84 47.6 C 96 47.6 103 54 103 62 C 103 70 97 74.6 87 74.6 L 44 75.4 C 35 75.4 28 70 28 62 Z"
    : "M 36 62 C 36 52 44 47 56 47 L 84 47 C 96 47 102 55 102 63 C 102 71 96 76 86 76 L 50 76 C 42 76 36 71 36 62 Z";
  return (
    <>
      {sprint && (
        <g className="cat-trails" fill="none" strokeLinecap="round">
          <path className="cat-trail cat-trail--1" d="M 2 44 H 34" stroke={`url(#${paints.trailCyan})`} strokeWidth={2.6} />
          <path className="cat-trail cat-trail--2" d="M 8 61 H 46" stroke={`url(#${paints.trailGold})`} strokeWidth={3} />
          <path className="cat-trail cat-trail--3" d="M 0 76 H 30" stroke={`url(#${paints.trailCyan})`} strokeWidth={2.2} />
          <g className="cat-spark cat-spark--1">
            <path d={SPARK} transform="translate(18 34)" fill="#ffd866" />
          </g>
          <g className="cat-spark cat-spark--2">
            <path d={SPARK} transform="translate(10 68) scale(0.8)" fill="#7fe9ff" />
          </g>
          <g className="cat-spark cat-spark--3">
            <circle cx={26} cy={52} r={2.4} fill={`url(#${paints.coin})`} stroke="#fff3bf" strokeWidth={0.7} />
          </g>
        </g>
      )}
      <Shadow cx={sprint ? 76 : 70} rx={sprint ? 40 : 35} cls={sprint ? "cat-shadow--gallop" : undefined} />
      <g transform={sprint ? "translate(8 0)" : undefined}>
        <g className={`cat-run cat-run--${gait}`} style={{ transformOrigin: "66px 80px" }}>
          <Silhouette
            fur={FAR_FUR}
            shapes={[leg(sprint ? 82 : 84, 69, "far-front", true), leg(sprint ? 44 : 53, 69, "far-hind", true)]}
          />
          <Silhouette
            fur={paints.fur}
            shapes={[
              sprint
                ? { d: "M 33 59 C 24 55 14 58 5 52", w: 7.4, cls: "cat-tail cat-tail--stream", origin: "33px 59px" }
                : { d: "M 41 61 C 29 61 23 50 29 38", w: 7.4, cls: "cat-tail cat-tail--wag", origin: "41px 61px" },
            ]}
          />
          <Silhouette
            fur={paints.fur}
            shapes={[{ d: body }, leg(sprint ? 90 : 91, 69, "near-front"), leg(sprint ? 37 : 45, 69, "near-hind")]}
          />
          {sprint ? (
            <Collar d="M 82 56 C 86 68 100 71 111 63" x={96} y={72.4} paints={paints} />
          ) : (
            <Collar d="M 79 55 C 83 67 96 70.6 108 62.6" x={93} y={72} paints={paints} />
          )}
          <Head
            x={sprint ? 104 : 100}
            y={sprint ? 43 : 42}
            tilt={sprint ? 5 : 0}
            look={sprint ? 4.5 : 3.5}
            eyes={sprint ? "keen" : "open"}
            mouth={sprint ? "open" : "smile"}
            ears={sprint ? "back" : "rest"}
            cls={sprint ? undefined : "cat-head cat-head--bob"}
            paints={paints}
          />
        </g>
      </g>
      {!sprint && (
        <g className="cat-motes">
          <circle className="cat-mote cat-mote--1" cx={56} cy={36} r={2.3} fill={`url(#${paints.coin})`} />
          <circle className="cat-mote cat-mote--2" cx={42} cy={26} r={1.8} fill="#7fe9ff" />
          <circle className="cat-mote cat-mote--3" cx={68} cy={22} r={1.5} fill="#ffe08a" />
        </g>
      )}
    </>
  );
}

function pose(mood: CatMood, paints: Paints): ReactNode {
  switch (mood) {
    case "sleeping":
      return <Sleeping paints={paints} />;
    case "working":
      return <Running sprint={false} paints={paints} />;
    case "hyper":
      return <Running sprint paints={paints} />;
    default:
      return <Sitting mood={mood} paints={paints} />;
  }
}

/** The mascot alone, on a 150 × 100 canvas whose ground line sits at y = 90. */
export function CatFigure({ mood, width = 150 }: { mood: CatMood; width?: number }) {
  const id = useId().replace(/[^a-zA-Z0-9]/g, "");
  const paints: Paints = {
    fur: `url(#fur${id})`,
    eye: `url(#eye${id})`,
    ear: `url(#ear${id})`,
    coin: `coin${id}`,
    glow: `glow${id}`,
    trailCyan: `cyan${id}`,
    trailGold: `gold${id}`,
    headClip: `head${id}`,
  };
  return (
    <svg
      className="cat"
      data-mood={mood}
      viewBox="0 0 150 100"
      width={width}
      height={(width * 100) / 150}
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={`fur${id}`} gradientUnits="userSpaceOnUse" x1="0" y1="-30" x2="0" y2="96">
          <stop offset="0.5" stopColor="#ffffff" />
          <stop offset="1" stopColor="#dfe3fb" />
        </linearGradient>
        <linearGradient id={`eye${id}`} gradientUnits="userSpaceOnUse" x1="0" y1="-3" x2="0" y2="8">
          <stop offset="0.35" stopColor={INK} />
          <stop offset="1" stopColor="#4658d8" />
        </linearGradient>
        <linearGradient id={`ear${id}`} gradientUnits="userSpaceOnUse" x1="0" y1="-30" x2="0" y2="-12">
          <stop offset="0" stopColor="#ffb9cc" />
          <stop offset="1" stopColor="#f7a3d0" />
        </linearGradient>
        <radialGradient id={`coin${id}`} cx="0.36" cy="0.3" r="0.8">
          <stop offset="0" stopColor="#fff3b0" />
          <stop offset="0.55" stopColor="#ffc93c" />
          <stop offset="1" stopColor="#f09819" />
        </radialGradient>
        <radialGradient id={`glow${id}`}>
          <stop offset="0.3" stopColor="#7fe9ff" stopOpacity="0.75" />
          <stop offset="1" stopColor="#7fe9ff" stopOpacity="0" />
        </radialGradient>
        <linearGradient id={`cyan${id}`} gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="46" y2="0">
          <stop offset="0" stopColor="#7fe9ff" stopOpacity="0" />
          <stop offset="1" stopColor="#7fe9ff" />
        </linearGradient>
        <linearGradient id={`gold${id}`} gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="46" y2="0">
          <stop offset="0" stopColor="#ffd866" stopOpacity="0" />
          <stop offset="1" stopColor="#ffd866" />
        </linearGradient>
        <clipPath id={`head${id}`}>
          <path d={HEAD} />
        </clipPath>
      </defs>
      {pose(mood, paints)}
    </svg>
  );
}

/** The brand mark: the mascot's face, redrawn with heavier lines so it reads at title-bar size. */
export function CatMark({ size = 24 }: { size?: number }) {
  return (
    <svg className="cat-mark" viewBox="0 0 48 44" width={size} height={(size * 44) / 48} aria-hidden="true">
      <g stroke={INK} strokeWidth={3.4} strokeLinejoin="round" fill="#fff">
        <path d="M 6.5 22 C 4.6 13.6 5.4 7 7.6 3.6 C 8.6 2.2 10.4 2.2 11.8 3.2 C 16 6 19.4 9.4 21.4 13 Z" />
        <path d="M 41.5 22 C 43.4 13.6 42.6 7 40.4 3.6 C 39.4 2.2 37.6 2.2 36.2 3.2 C 32 6 28.6 9.4 26.6 13 Z" />
      </g>
      <path d="M 9.4 17 C 8.6 12.6 8.8 9.4 9.8 7.2 C 12.6 9 15 11.4 16.8 14 Z" fill={PINK} />
      <path d="M 38.6 17 C 39.4 12.6 39.2 9.4 38.2 7.2 C 35.4 9 33 11.4 31.2 14 Z" fill={PINK} />
      <path
        d="M 3.6 25.4 C 3.6 15.4 11.6 10.4 24 10.4 C 36.4 10.4 44.4 15.4 44.4 25.4 C 44.4 36 35.6 41.6 24 41.6 C 12.4 41.6 3.6 36 3.6 25.4 Z"
        fill="#fff"
        stroke={INK}
        strokeWidth={3.4}
      />
      <ellipse cx={10.6} cy={31} rx={3.4} ry={2.2} fill={PINK} opacity={0.6} />
      <ellipse cx={37.4} cy={31} rx={3.4} ry={2.2} fill={PINK} opacity={0.6} />
      <ellipse cx={16} cy={25} rx={3.5} ry={4.3} fill={INK} />
      <ellipse cx={32} cy={25} rx={3.5} ry={4.3} fill={INK} />
      <circle cx={14.9} cy={23.3} r={1.4} fill="#fff" />
      <circle cx={30.9} cy={23.3} r={1.4} fill="#fff" />
      <path d="M 22.2 29.4 Q 24 28.8 25.8 29.4 Q 25.2 31.6 24 31.8 Q 22.8 31.6 22.2 29.4 Z" fill="#f4809f" />
      <path
        d="M 20.4 33 Q 22.2 35.4 24 33.2 Q 25.8 35.4 27.6 33"
        fill="none"
        stroke={INK}
        strokeWidth={1.7}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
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
