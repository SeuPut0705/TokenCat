// The TokenCat mascot: a vector character drawn in code, so it stays sharp at any pixel density. Each mood has
// its own pose (sit, curl, trot, sprint) and face, each coat its own colours and markings; the motion itself
// lives in `app.css` (`cat-*` classes) and only ever animates `transform` and `opacity`.

import { useId, type CSSProperties, type ReactNode } from "react";

import { useHub } from "../hub";
import { moodKey, type Translate } from "../i18n";
import type { CatSkin } from "../skins";
import type { CatMood } from "../types";

const INK = "#1d2147";
const PINK = "#ff9fb8";
const COLLAR = "#3f5cf2";
const GINGER = "#f6a650";
const SOOT = "#4d4a68";
const TABBY = "#e08a3c";
const CREAM = "#fff6e6";
/** Half the outline's width, in drawing units (1 unit = 1 CSS pixel at the stage's size). */
const OUTLINE = 2.3;

type BodyPose = "sit" | "curl" | "trot" | "sprint";

/** What a skin changes about the drawing. Anything left out falls back to the fur. */
interface Coat {
  /** Fur, lit from above: top and bottom of the gradient. */
  fur: readonly [string, string];
  /** Legs on the far side of the body. */
  far: string;
  /** Soft inner lines (the sleeping cat's haunch). */
  shade: string;
  /** Lines drawn on the fur: closed eyes, brows. */
  line: string;
  legs?: string;
  tail?: string;
  tailTip?: string;
  earL?: string;
  earR?: string;
  /** Light eyes with a pupil (top and bottom of the iris) instead of the solid dark ones. */
  iris?: readonly [string, string];
  cheek: number;
  /** Markings on the head, in the head's own coordinates. */
  head?: ReactNode;
  /** Markings on the body of a pose, clipped to it. */
  body?: (pose: BodyPose) => ReactNode;
}

const stripes = (paths: readonly string[]) => (
  <g stroke={TABBY} strokeWidth={2.4} strokeLinecap="round" fill="none">
    {paths.map((d) => (
      <path key={d} d={d} />
    ))}
  </g>
);

const COATS: Record<CatSkin, Coat> = {
  snow: { fur: ["#ffffff", "#dfe3fb"], far: "#cdd2f3", shade: "#c9cff2", line: INK, cheek: 0.5 },
  cheese: {
    fur: ["#ffc878", "#f5a14c"],
    far: "#dc8a3c",
    shade: TABBY,
    line: INK,
    cheek: 0.55,
    head: (
      <>
        <ellipse cx={0} cy={13} rx={13.5} ry={9.5} fill={CREAM} />
        {stripes(["M 0 -22.4 L 0 -15", "M -6.4 -21.4 L -5.4 -15.6", "M 6.4 -21.4 L 5.4 -15.6"])}
        {stripes(["M -27 -1 L -21.6 0", "M -26.4 4.6 L -21.4 4.6", "M 27 -1 L 21.6 0", "M 26.4 4.6 L 21.4 4.6"])}
      </>
    ),
    body: (pose) =>
      pose === "sit" ? (
        <>
          <ellipse cx={72} cy={81} rx={12} ry={13} fill={CREAM} />
          {stripes(["M 46 74 L 53.4 75", "M 47 81 L 54 81", "M 98 74 L 90.6 75", "M 97 81 L 90 81"])}
        </>
      ) : pose === "curl" ? (
        stripes(["M 78 54 L 80 64", "M 90 55 L 93 65", "M 102 59 L 105 68"])
      ) : (
        <>
          <ellipse cx={70} cy={79.6} rx={34} ry={8} fill={CREAM} />
          {stripes(["M 48 45 L 49.4 55", "M 59 45 L 59.4 56", "M 70 45 L 69.4 55"])}
        </>
      ),
  },
  tuxedo: {
    fur: ["#4c5285", "#31355c"],
    far: "#c9cef0",
    shade: "#666da3",
    line: "#eef0ff",
    legs: "#ffffff",
    tailTip: "#ffffff",
    iris: ["#ffe27a", "#f2a12c"],
    cheek: 0.75,
    head: <path d="M 0 -5 C 5 1 16.5 6 18.5 23 L -18.5 23 C -16.5 6 -5 1 0 -5 Z" fill="#ffffff" />,
    body: (pose) =>
      pose === "sit" ? (
        <ellipse cx={72} cy={77} rx={13} ry={16} fill="#ffffff" />
      ) : pose === "curl" ? null : (
        <>
          <ellipse cx={93} cy={74} rx={15} ry={10} fill="#ffffff" />
          <ellipse cx={66} cy={80.4} rx={30} ry={6} fill="#ffffff" />
        </>
      ),
  },
  calico: {
    fur: ["#ffffff", "#e6e3f3"],
    far: "#d2cfe6",
    shade: "#cfcbe6",
    line: INK,
    tail: GINGER,
    tailTip: SOOT,
    earL: GINGER,
    earR: SOOT,
    cheek: 0.5,
    head: (
      <>
        <path d="M -28 -24 L 3 -24 C 2 -10 -7 2 -28 7 Z" fill={GINGER} />
        <path d="M 28 -24 L 9 -24 C 10 -13 18 -6 28 -4 Z" fill={SOOT} />
      </>
    ),
    body: (pose) =>
      pose === "sit" ? (
        <>
          <ellipse cx={51} cy={78} rx={10} ry={12} fill={GINGER} />
          <ellipse cx={95} cy={85} rx={9} ry={8} fill={SOOT} />
        </>
      ) : pose === "curl" ? (
        <>
          <ellipse cx={86} cy={57} rx={15} ry={9} fill={GINGER} />
          <ellipse cx={113} cy={72} rx={10} ry={11} fill={SOOT} />
        </>
      ) : (
        <>
          <ellipse cx={63} cy={48} rx={14} ry={9} fill={GINGER} />
          <ellipse cx={38} cy={57} rx={11} ry={10} fill={SOOT} />
        </>
      ),
  },
};

const HEAD = "M -27 1 C -27 -15 -16 -23 0 -23 C 16 -23 27 -15 27 1 C 27 15 15 22 0 22 C -15 22 -27 15 -27 1 Z";
const EAR_L = "M -25 -6 C -28 -17 -27 -28 -24 -33 C -23 -35.5 -20.5 -36 -18.5 -34.5 C -12 -30 -7 -26 -3 -20 Z";
const EAR_R = "M 25 -6 C 28 -17 27 -28 24 -33 C 23 -35.5 20.5 -36 18.5 -34.5 C 12 -30 7 -26 3 -20 Z";
const INNER_L = "M -22.4 -12 C -23.6 -19 -23.2 -25 -21.8 -29 C -17 -26 -13 -22.6 -10 -19 Z";
const INNER_R = "M 22.4 -12 C 23.6 -19 23.2 -25 21.8 -29 C 17 -26 13 -22.6 10 -19 Z";

/** One figure's paints: its coat plus references to its own gradients and clip. */
interface Paints {
  coat: Coat;
  fur: string;
  eye: string;
  ear: string;
  coin: string;
  glow: string;
  trailCyan: string;
  trailGold: string;
  headClip: string;
}

function usePaints(skin: CatSkin): { paints: Paints; defs: ReactNode } {
  const id = useId().replace(/[^a-zA-Z0-9]/g, "");
  const coat = COATS[skin];
  const url = (name: string) => `url(#${name}${id})`;
  const paints: Paints = {
    coat,
    fur: url("fur"),
    eye: url("eye"),
    ear: url("ear"),
    coin: url("coin"),
    glow: url("glow"),
    trailCyan: url("cyan"),
    trailGold: url("gold"),
    headClip: url("head"),
  };
  const [irisTop, irisBottom] = coat.iris ?? [INK, "#4658d8"];
  const defs = (
    <defs>
      <linearGradient id={`fur${id}`} gradientUnits="userSpaceOnUse" x1="0" y1="-30" x2="0" y2="96">
        <stop offset="0.5" stopColor={coat.fur[0]} />
        <stop offset="1" stopColor={coat.fur[1]} />
      </linearGradient>
      <linearGradient id={`eye${id}`} gradientUnits="userSpaceOnUse" x1="0" y1="-3" x2="0" y2="8">
        <stop offset={coat.iris ? 0 : 0.35} stopColor={irisTop} />
        <stop offset="1" stopColor={irisBottom} />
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
  );
  return { paints, defs };
}

/** A piece of a silhouette: a closed blob, or (with `w`) a round-capped tube such as a leg or the tail. */
interface Shape {
  d: string;
  w?: number;
  /** Overrides the fur paint. */
  fill?: string;
  /** `false` keeps the piece out of the outline pass (inner ears). */
  ink?: boolean;
  cls?: string;
  /** `transform-origin` in drawing units: the joint the piece turns about. */
  origin?: string;
  style?: CSSProperties;
  /** Pieces that hang off this one and move with it (a shin on a thigh, the tail's tip on its base). */
  kids?: readonly Shape[];
  /** Markings painted over the fur and clipped to the piece. */
  marks?: ReactNode;
}

function Marked({ d, children }: { d: string; children: ReactNode }) {
  const id = `mark${useId().replace(/[^a-zA-Z0-9]/g, "")}`;
  return (
    <>
      <clipPath id={id}>
        <path d={d} />
      </clipPath>
      <g clipPath={`url(#${id})`}>{children}</g>
    </>
  );
}

interface SilhouetteProps {
  shapes: readonly Shape[];
  fur: string;
  outline?: number;
}

/**
 * Draws shapes as one silhouette: every piece first in ink, a little fatter, then every piece again in fur.
 * Overlapping pieces therefore share a single clean outline, even while their joints turn.
 */
function Silhouette({ shapes, fur, outline = OUTLINE }: SilhouetteProps) {
  const draw = (shape: Shape, ink: boolean, key: string): ReactNode => {
    if (ink && shape.ink === false) return null;
    const tube = shape.w != null;
    const paint = ink ? INK : (shape.fill ?? fur);
    return (
      <g
        key={key}
        className={shape.cls}
        style={shape.origin ? { transformOrigin: shape.origin, ...shape.style } : shape.style}
      >
        <path
          d={shape.d}
          fill={tube ? "none" : paint}
          stroke={tube || ink ? paint : "none"}
          strokeWidth={tube ? (shape.w ?? 0) + (ink ? outline * 2 : 0) : outline * 2}
        />
        {!ink && shape.marks ? <Marked d={shape.d}>{shape.marks}</Marked> : null}
        {shape.kids?.map((kid, index) => draw(kid, ink, `${key}-${index}`))}
      </g>
    );
  };
  return (
    <g strokeLinecap="round" strokeLinejoin="round">
      {shapes.map((shape, index) => draw(shape, true, `ink-${index}`))}
      {shapes.map((shape, index) => draw(shape, false, `fur-${index}`))}
    </g>
  );
}

type Eyes = "open" | "curious" | "wide" | "closed" | "keen";
type Mouth = "smile" | "open" | "gasp" | "doze";
type Ears = "rest" | "twitch" | "back" | "perk";

function Eye({ cx, kind, paints, still }: { cx: number; kind: Eyes; paints: Paints; still?: boolean }) {
  const { coat } = paints;
  const side = cx < 0 ? -1 : 1;
  if (kind === "closed") {
    return (
      <path
        d={`M ${cx - 4.6} 2.4 Q ${cx} 7 ${cx + 4.6} 2.4`}
        fill="none"
        stroke={coat.line}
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
  const rim = coat.iris ? { stroke: INK, strokeWidth: 1.1 } : {};
  const outer = cx + side * rx;
  const inner = cx - side * rx;
  return (
    <g className={still ? undefined : "cat-blink"} style={{ transformOrigin: `${cx}px 2.4px` }}>
      {kind === "keen" ? (
        // The lid is the eye's own flat, slanted top: the look of a cat that means it.
        <path
          d={`M ${outer} -3.8 L ${inner} -0.8 C ${inner} 5 ${cx - side * 2.6} 7.7 ${cx} 7.7 C ${cx + side * 2.6} 7.7 ${outer} 5 ${outer} -3.8 Z`}
          fill={paints.eye}
          {...rim}
        />
      ) : (
        <ellipse cx={cx} cy={2} rx={rx} ry={ry} fill={paints.eye} {...rim} />
      )}
      {coat.iris && <ellipse cx={cx} cy={2.6} rx={2.1} ry={kind === "keen" ? 3 : 3.7} fill={INK} />}
      {kind === "keen" ? (
        <>
          <path
            d={`M ${outer + side * 1.6} -5.4 L ${inner - side * 1} -2`}
            stroke={coat.line}
            strokeWidth={2}
            strokeLinecap="round"
          />
          <path
            className="cat-glint"
            style={{ transformOrigin: `${cx - 1.2}px 2px` }}
            d={`M ${cx - 1.2} -0.8 Q ${cx - 0.8} 1.6 ${cx + 1.6} 2 Q ${cx - 0.8} 2.4 ${cx - 1.2} 4.8 Q ${cx - 1.6} 2.4 ${cx - 4} 2 Q ${cx - 1.6} 1.6 ${cx - 1.2} -0.8 Z`}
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
  /** The brand mark: heavier outline, no whiskers, no blinking. */
  mark?: boolean;
}

function Head({ x, y, tilt = 0, look = 0, eyes, mouth, ears = "rest", cls, paints, mark }: HeadProps) {
  const { coat } = paints;
  const earClass = (side: "l" | "r") => (ears === "rest" ? undefined : `cat-ear cat-ear--${ears}-${side}`);
  return (
    <g transform={`translate(${x} ${y}) rotate(${tilt} 0 20)`}>
      <g className={cls} style={{ transformOrigin: "0px 20px" }}>
        <Silhouette
          fur={paints.fur}
          outline={mark ? 3.3 : OUTLINE}
          shapes={[
            { d: EAR_L, fill: coat.earL, cls: earClass("l"), origin: "-14px -14px" },
            { d: EAR_R, fill: coat.earR, cls: earClass("r"), origin: "14px -14px" },
            { d: INNER_L, ink: false, fill: paints.ear, cls: earClass("l"), origin: "-14px -14px" },
            { d: INNER_R, ink: false, fill: paints.ear, cls: earClass("r"), origin: "14px -14px" },
            { d: HEAD },
          ]}
        />
        <g clipPath={paints.headClip}>
          <g transform={`translate(${look} 0)`}>
            {coat.head}
            <ellipse cx={-18.5} cy={9.6} rx={4.6} ry={3} fill={PINK} opacity={coat.cheek} />
            <ellipse cx={18.5} cy={9.6} rx={4.6} ry={3} fill={PINK} opacity={coat.cheek} />
            <Eye cx={-11} kind={eyes} paints={paints} still={mark} />
            <Eye cx={11} kind={eyes} paints={paints} still={mark} />
            <path d="M -2.3 6.5 Q 0 5.7 2.3 6.5 Q 1.5 9.1 0 9.3 Q -1.5 9.1 -2.3 6.5 Z" fill="#f4809f" />
            {mouth === "smile" && (
              <path
                d="M -4.6 10.6 Q -2.3 13.6 0 10.8 Q 2.3 13.6 4.6 10.6"
                fill="none"
                stroke={INK}
                strokeWidth={mark ? 2.1 : 1.7}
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
        {!mark && (
          <g stroke={INK} strokeWidth={1.3} strokeLinecap="round" opacity={0.55}>
            <path d="M 27.5 5.4 L 33.4 4" />
            <path d="M 27.4 9.6 L 33 10.6" />
            <path d="M -27.5 5.4 L -33.4 4" />
            <path d="M -27.4 9.6 L -33 10.6" />
          </g>
        )}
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
        <circle className="cat-token__glow" cx={x} cy={y} r={10} fill={paints.glow} />
        <circle cx={x} cy={y} r={4.7} fill={paints.coin} stroke={INK} strokeWidth={1.9} />
        <circle cx={x} cy={y} r={2.5} fill="none" stroke="#fff6c9" strokeWidth={0.9} opacity={0.9} />
        <circle cx={x - 1.5} cy={y - 1.7} r={0.9} fill="#fff" opacity={0.9} />
      </g>
    </>
  );
}

/** A four-point sparkle centred on the origin. */
const SPARK = "M 0 -4 Q 0.5 -0.5 4 0 Q 0.5 0.5 0 4 Q -0.5 0.5 -4 0 Q -0.5 -0.5 0 -4 Z";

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

interface TailSpec {
  kind: string;
  /** Where the tail leaves the body. */
  root: readonly [number, number];
  /** Where the tip segment hangs off the base. */
  joint: readonly [number, number];
  /** The two segments, without their leading `M`. */
  base: string;
  tip: string;
  w: number;
}

/** A tail in two segments, so the tip can lag the base and the whole thing reads as a wave. */
function tail({ kind, root, joint, base, tip, w }: TailSpec, coat: Coat): Shape {
  return {
    d: `M ${root[0]} ${root[1]} ${base}`,
    w,
    fill: coat.tail,
    cls: `cat-tail cat-tail--${kind}`,
    origin: `${root[0]}px ${root[1]}px`,
    kids: [
      {
        d: `M ${joint[0]} ${joint[1]} ${tip}`,
        w,
        fill: coat.tailTip ?? coat.tail,
        cls: `cat-tail-tip cat-tail-tip--${kind}`,
        origin: `${joint[0]}px ${joint[1]}px`,
      },
    ],
  };
}

const TAILS = {
  curl: { kind: "curl", root: [92, 84], joint: [111, 63], base: "C 108 86 117 75 111 63", tip: "C 109 58 111 53 115 51", w: 7.5 },
  bristle: { kind: "bristle", root: [92, 83], joint: [109, 66], base: "C 102 84 109 76 109 66", tip: "C 109 62 108.6 58 108 54", w: 10.5 },
  wag: { kind: "wag", root: [41, 61], joint: [27, 50], base: "C 33 61 27.6 56 27 50", tip: "C 26.4 45 27 41 29.4 38", w: 7.4 },
  stream: { kind: "stream", root: [33, 59], joint: [19, 55.4], base: "C 27 56.4 22 56 19 55.4", tip: "C 14 54.4 9 56 5 52", w: 7.4 },
} as const satisfies Record<string, TailSpec>;

/** Idle, waiting and alert share the sitting pose; the face, ears and tail tell them apart. */
function Sitting({ mood, paints }: { mood: "idle" | "waiting" | "alert"; paints: Paints }) {
  const { coat } = paints;
  const alert = mood === "alert";
  const waiting = mood === "waiting";
  return (
    <>
      <Shadow cx={73} rx={30} />
      <g className={alert ? "cat-startle" : undefined} style={{ transformOrigin: "72px 90px" }}>
        <Silhouette fur={paints.fur} shapes={[tail(alert ? TAILS.bristle : TAILS.curl, coat)]} />
        <g className="cat-breathe" style={{ transformOrigin: "72px 90px" }}>
          <Silhouette
            fur={paints.fur}
            shapes={[
              {
                d: "M 58 60 C 49 70 46 82 49.5 87.5 C 51 90.4 93 90.4 94.5 87.5 C 98 82 95 70 86 60 Z",
                marks: coat.body?.("sit"),
              },
            ]}
          />
          <g
            fill={coat.legs ?? paints.fur}
            stroke={INK}
            strokeWidth={2.1}
            strokeLinecap="round"
            strokeLinejoin="round"
          >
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
  const { coat } = paints;
  return (
    <>
      <Shadow cx={76} rx={45} />
      <g className="cat-slumber" style={{ transformOrigin: "80px 90px" }}>
        <Silhouette
          fur={paints.fur}
          shapes={[
            {
              d: "M 46 90 C 40 90 38 84 40 78 C 44 64 62 56 82 56 C 104 56 119 68 119 80 C 119 87 114 90 108 90 Z",
              marks: coat.body?.("curl"),
            },
          ]}
        />
        <path
          d="M 96 64 C 104 68 108 74 108 80"
          fill="none"
          stroke={coat.shade}
          strokeWidth={1.6}
          strokeLinecap="round"
          opacity={0.7}
        />
      </g>
      <Silhouette
        fur={paints.fur}
        shapes={[
          { d: "M 113.5 80 C 114 88 103 87 95 86.6", w: 7.2, fill: coat.tail },
          { d: "M 95 86.6 C 90 86.3 86 86.2 81 85.4", w: 7.2, fill: coat.tailTip ?? coat.tail },
        ]}
      />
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
  const { coat } = paints;
  const gait = sprint ? "gallop" : "trot";
  /**
   * A leg with a hip and a knee. `delay` shifts its place in the stride cycle (seconds, negative) and `rest`
   * is the hip angle it holds when motion is reduced.
   */
  const leg = (x: number, end: "front" | "hind", delay: number, rest: number, far = false): Shape => {
    const phase = { animationDelay: `${delay}s` };
    const fill = far ? coat.far : coat.legs;
    return {
      d: `M ${x} 69 L ${x} 78`,
      w: 7.4,
      fill,
      cls: `cat-hip cat-hip--${gait}-${end}`,
      origin: `${x}px 69px`,
      style: { ...phase, "--rest": `${rest}deg` } as CSSProperties,
      kids: [
        {
          d: `M ${x} 78 L ${x} 85.8`,
          w: 7.4,
          fill,
          cls: `cat-knee cat-knee--${gait}-${end}`,
          origin: `${x}px 78px`,
          style: phase,
        },
      ],
    };
  };
  const body = sprint
    ? "M 28 62 C 28 53 36 48.6 48 48.6 L 84 47.6 C 96 47.6 103 54 103 62 C 103 70 97 74.6 87 74.6 L 44 75.4 C 35 75.4 28 70 28 62 Z"
    : "M 36 62 C 36 52 44 47 56 47 L 84 47 C 96 47 102 55 102 63 C 102 71 96 76 86 76 L 50 76 C 42 76 36 71 36 62 Z";
  // Trot: diagonal legs share a phase, half a cycle from the other pair. Gallop: the far legs land a beat late.
  const legs = sprint
    ? {
        far: [leg(82, "front", -0.05, -50, true), leg(44, "hind", -0.05, 48, true)],
        near: [leg(90, "front", 0, -56), leg(37, "hind", 0, 54)],
      }
    : {
        far: [leg(84, "front", -0.3, 20, true), leg(53, "hind", 0, -20, true)],
        near: [leg(91, "front", 0, -20), leg(45, "hind", -0.3, 20)],
      };
  return (
    <>
      {sprint && (
        <g className="cat-trails" fill="none" strokeLinecap="round">
          <path className="cat-trail cat-trail--1" d="M 2 44 H 34" stroke={paints.trailCyan} strokeWidth={2.6} />
          <path className="cat-trail cat-trail--2" d="M 8 61 H 46" stroke={paints.trailGold} strokeWidth={3} />
          <path className="cat-trail cat-trail--3" d="M 0 76 H 30" stroke={paints.trailCyan} strokeWidth={2.2} />
          <g className="cat-spark cat-spark--1">
            <path d={SPARK} transform="translate(18 34)" fill="#ffd866" />
          </g>
          <g className="cat-spark cat-spark--2">
            <path d={SPARK} transform="translate(10 68) scale(0.8)" fill="#7fe9ff" />
          </g>
          <g className="cat-spark cat-spark--3">
            <circle cx={26} cy={52} r={2.4} fill={paints.coin} stroke="#fff3bf" strokeWidth={0.7} />
          </g>
        </g>
      )}
      <Shadow cx={sprint ? 76 : 70} rx={sprint ? 40 : 35} cls={`cat-shadow--${gait}`} />
      <g transform={sprint ? "translate(8 0)" : undefined}>
        <g className={`cat-run cat-run--${gait}`} style={{ transformOrigin: "66px 80px" }}>
          <Silhouette fur={coat.far} shapes={legs.far} />
          <Silhouette fur={paints.fur} shapes={[tail(sprint ? TAILS.stream : TAILS.wag, coat)]} />
          <Silhouette
            fur={paints.fur}
            shapes={[{ d: body, marks: coat.body?.(sprint ? "sprint" : "trot") }, ...legs.near]}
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
            cls={sprint ? "cat-head cat-head--surge" : "cat-head cat-head--bob"}
            paints={paints}
          />
        </g>
      </g>
      {!sprint && (
        <g className="cat-motes">
          <circle className="cat-mote cat-mote--1" cx={56} cy={36} r={2.3} fill={paints.coin} />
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

interface CatFigureProps {
  mood: CatMood;
  /** Defaults to the coat chosen in Settings. */
  skin?: CatSkin;
  width?: number;
}

/** The mascot alone, on a 150 × 100 canvas whose ground line sits at y = 90. */
export function CatFigure({ mood, skin, width = 150 }: CatFigureProps) {
  const chosen = useHub().skin;
  const { paints, defs } = usePaints(skin ?? chosen);
  return (
    <svg
      className="cat"
      data-mood={mood}
      viewBox="0 0 150 100"
      width={width}
      height={(width * 100) / 150}
      aria-hidden="true"
    >
      {defs}
      {pose(mood, paints)}
    </svg>
  );
}

/** The brand mark: the mascot's own face in the chosen coat, with heavier lines so it reads at title-bar size. */
export function CatMark({ size = 24 }: { size?: number }) {
  const { paints, defs } = usePaints(useHub().skin);
  return (
    <svg className="cat-mark" viewBox="-31.5 -40 63 66" width={size} height={(size * 66) / 63} aria-hidden="true">
      {defs}
      <Head x={0} y={0} eyes="open" mouth="smile" paints={paints} mark />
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
