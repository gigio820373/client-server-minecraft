import React, { createContext, useContext } from "react";
import { AbsoluteFill, Easing, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";
import { C, FONT } from "../config/theme";

/* ---------- layout ---------- */

export interface Layout {
  w: number;
  h: number;
  isV: boolean;
  /** 1 at 1080 px on the short side. */
  u: number;
  /** Space kept free: in 9:16 the bottom and right edges hold the social apps' buttons. */
  safe: { top: number; right: number; bottom: number; left: number };
}

export function useLayout(): Layout {
  const { width: w, height: h } = useVideoConfig();
  const isV = h > w;
  const u = Math.min(w, h) / 1080;
  const safe = isV
    ? { top: h * 0.085, right: w * 0.13, bottom: h * 0.2, left: w * 0.065 }
    : { top: h * 0.09, right: w * 0.06, bottom: h * 0.1, left: w * 0.06 };
  return { w, h, isV, u, safe };
}

/* ---------- scene clock ---------- */

const Clock = createContext({ lead: 0, length: 1, tail: 0 });

/** Puts "0" at the scene's own start, after the half of the transition that leads into it. */
export const SceneClock: React.FC<{ lead: number; length: number; tail: number; children: React.ReactNode }> = ({
  lead,
  length,
  tail,
  children,
}) => <Clock.Provider value={{ lead, length, tail }}>{children}</Clock.Provider>;

/** Time since the scene started: f in frames, s in seconds; len is the scene's own length in seconds. */
export function useT() {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const { lead, length, tail } = useContext(Clock);
  const f = frame - lead;
  return { f, s: f / fps, fps, len: (length - lead - tail) / fps };
}

/* ---------- motion helpers ---------- */

export const clamp = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
export const EASE = Easing.bezier(0.22, 1, 0.36, 1);
export const EASE_IN_OUT = Easing.bezier(0.65, 0, 0.35, 1);

/** 0 → 1 between two seconds, with a cinematic ease. */
export function ramp(s: number, from: number, to: number, ease = EASE) {
  return interpolate(s, [from, to], [0, 1], { ...clamp, easing: ease });
}

/** A spring that starts at second `at`. */
export function pop(f: number, fps: number, at: number, damping = 14, mass = 0.8) {
  return spring({ frame: f - at * fps, fps, config: { damping, mass, stiffness: 140 } });
}

/** Deterministic pseudo-random numbers, so every render is the same. */
export function rand(seed: number) {
  const x = Math.sin(seed * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}

/** Smooth noise in [-1, 1] for live-looking values. */
export function wobble(t: number, seed = 1) {
  return (
    Math.sin(t * 1.7 + seed) * 0.5 + Math.sin(t * 3.1 + seed * 2.3) * 0.3 + Math.sin(t * 7.3 + seed * 5.1) * 0.2
  );
}

/* ---------- background ---------- */

export const Background: React.FC<{ tint?: string; intensity?: number }> = ({ tint = C.ember, intensity = 1 }) => {
  const frame = useCurrentFrame();
  const { u, w, h } = useLayout();
  const t = frame / 60;
  const gx = 50 + Math.sin(t * 0.21) * 18;
  const gy = 40 + Math.cos(t * 0.17) * 14;
  const step = 64 * u;
  return (
    <AbsoluteFill style={{ background: C.deep, overflow: "hidden" }}>
      <AbsoluteFill
        style={{
          background: `radial-gradient(circle at ${gx}% ${gy}%, ${tint}2e 0%, transparent ${48 * intensity}%),
            radial-gradient(circle at ${100 - gx}% ${100 - gy / 2}%, ${C.moss}14 0%, transparent 45%)`,
        }}
      />
      <AbsoluteFill
        style={{
          backgroundImage: `linear-gradient(${C.ink}0d 1px, transparent 1px), linear-gradient(90deg, ${C.ink}0d 1px, transparent 1px)`,
          backgroundSize: `${step}px ${step}px`,
          backgroundPosition: `${(frame * 0.15) % step}px ${(frame * 0.1) % step}px`,
          maskImage: `radial-gradient(ellipse ${w * 0.6}px ${h * 0.6}px at 50% 50%, black 30%, transparent 100%)`,
          WebkitMaskImage: `radial-gradient(ellipse ${w * 0.6}px ${h * 0.6}px at 50% 50%, black 30%, transparent 100%)`,
        }}
      />
      <AbsoluteFill style={{ background: `radial-gradient(ellipse at center, transparent 55%, ${C.deep} 100%)` }} />
    </AbsoluteFill>
  );
};

/* ---------- fitting a design box into the space ---------- */

/** Draws children in a box of design units and scales it to fill the area given. */
export const Fit: React.FC<{
  w: number;
  h: number;
  area: { x: number; y: number; w: number; h: number };
  children: React.ReactNode;
  style?: React.CSSProperties;
}> = ({ w, h, area, children, style }) => {
  const k = Math.min(area.w / w, area.h / h);
  return (
    <div
      style={{
        position: "absolute",
        left: area.x + (area.w - w * k) / 2,
        top: area.y + (area.h - h * k) / 2,
        width: w,
        height: h,
        transform: `scale(${k})`,
        transformOrigin: "0 0",
        ...style,
      }}
    >
      {children}
    </div>
  );
};

/* ---------- kinetic type ---------- */

/**
 * Words rise in one after another. Words between *stars* are in the accent colour.
 * `at` is the second the first word starts.
 */
export const Kinetic: React.FC<{
  text: string;
  at?: number;
  size: number;
  weight?: number;
  color?: string;
  accent?: string;
  stagger?: number;
  align?: "left" | "center";
  lineHeight?: number;
  out?: number;
  style?: React.CSSProperties;
}> = ({ text, at = 0, size, weight = 800, color = C.ink, accent = C.ember, stagger = 0.07, align = "left", lineHeight = 1.05, out, style }) => {
  const { f, s, fps } = useT();
  const words = text.split(" ");
  let lit = false;
  const leave = out === undefined ? 0 : ramp(s, out, out + 0.35, EASE_IN_OUT);
  return (
    <div
      style={{
        fontFamily: FONT.sans,
        fontSize: size,
        fontWeight: weight,
        lineHeight,
        letterSpacing: -0.025 * size,
        color,
        textAlign: align,
        opacity: 1 - leave,
        transform: `translateY(${-leave * size * 0.4}px)`,
        ...style,
      }}
    >
      {words.map((raw, i) => {
        const starts = raw.startsWith("*");
        const ends = raw.endsWith("*") || raw.endsWith("*.") || raw.endsWith("*,");
        if (starts) lit = true;
        const word = raw.replace(/\*/g, "");
        const isLit = lit;
        if (ends) lit = false;
        const p = pop(f, fps, at + i * stagger, 15, 0.7);
        return (
          <span
            key={i}
            style={{
              display: "inline-block",
              marginRight: size * 0.24,
              color: isLit ? accent : undefined,
              opacity: interpolate(p, [0, 0.6], [0, 1], clamp),
              transform: `translateY(${(1 - p) * size * 0.55}px)`,
              textShadow: isLit ? `0 0 ${size * 0.5}px ${accent}55` : undefined,
            }}
          >
            {word}
          </span>
        );
      })}
    </div>
  );
};

/** Small uppercase label above a headline. */
export const Eyebrow: React.FC<{ text: string; at?: number; size: number; color?: string }> = ({
  text,
  at = 0,
  size,
  color = C.ember,
}) => {
  const { s } = useT();
  const p = ramp(s, at, at + 0.5);
  return (
    <div
      style={{
        fontFamily: FONT.mono,
        fontSize: size,
        fontWeight: 600,
        letterSpacing: size * 0.18,
        textTransform: "uppercase",
        color,
        opacity: p,
        transform: `translateX(${(1 - p) * -size}px)`,
        marginBottom: size * 0.9,
        display: "flex",
        alignItems: "center",
        gap: size * 0.6,
      }}
    >
      <span style={{ width: size * 2.2 * p, height: 2, background: color, display: "inline-block" }} />
      {text}
    </div>
  );
};

/* ---------- feature scene frame ---------- */

/**
 * The common shape of a feature scene: words on one side (on top in 9:16), the moving
 * picture on the other, with a slow camera push on the picture.
 */
export const FeatureFrame: React.FC<{
  eyebrow: string;
  title: string;
  sub?: string;
  /** Design size of the picture, per orientation. */
  box: { h: [number, number]; v: [number, number] };
  tint?: string;
  children: React.ReactNode;
  titleAt?: number;
  /** Bigger picture: the words take less room. */
  wide?: boolean;
  /** Pixels kept free under the picture, for a credits line. */
  footer?: number;
}> = ({ eyebrow, title, sub, box, tint, children, titleAt = 0.1, wide, footer = 0 }) => {
  const L = useLayout();
  const { s, len } = useT();
  const { u, w, h, isV, safe } = L;
  const push = interpolate(s, [0, len], [1, 1.045], clamp);
  const drift = interpolate(s, [0, len], [12, -12], clamp) * u;
  const textW = isV ? w - safe.left - safe.right : (wide ? 0.3 : 0.36) * w;
  const titleSize = (isV ? 72 : wide ? 62 : 70) * u;
  const text = (
    <div style={{ width: textW }}>
      <Eyebrow text={eyebrow} at={titleAt} size={(isV ? 24 : 20) * u} color={tint ?? C.ember} />
      <Kinetic text={title} at={titleAt + 0.15} size={titleSize} accent={tint ?? C.ember} />
      {sub && (
        <Kinetic
          text={sub}
          at={titleAt + 0.7}
          size={(isV ? 32 : 28) * u}
          weight={400}
          color={C.dim}
          stagger={0.025}
          lineHeight={1.35}
          style={{ marginTop: 28 * u }}
        />
      )}
    </div>
  );
  const [bw, bh] = isV ? box.v : box.h;
  const area = isV
    ? { x: safe.left, y: h * 0.32, w: w - safe.left - safe.right, h: h - h * 0.32 - safe.bottom - footer }
    : { x: safe.left + textW + w * 0.04, y: safe.top, w: w - safe.left - textW - w * 0.04 - safe.right, h: h - safe.top - safe.bottom - footer };
  return (
    <AbsoluteFill>
      <Background tint={tint} />
      <div style={{ position: "absolute", left: safe.left, top: isV ? safe.top : 0, height: isV ? h * 0.32 - safe.top : h, display: "flex", alignItems: isV ? "flex-start" : "center" }}>
        {text}
      </div>
      <div style={{ position: "absolute", inset: 0, transform: `scale(${push}) translateX(${drift}px)`, transformOrigin: isV ? "50% 70%" : "70% 50%" }}>
        <Fit w={bw} h={bh} area={area}>
          {children}
        </Fit>
      </div>
    </AbsoluteFill>
  );
};

/* ---------- small UI pieces ---------- */

export const Panel: React.FC<{ children: React.ReactNode; style?: React.CSSProperties; glow?: string; title?: string }> = ({
  children,
  style,
  glow,
  title,
}) => (
  <div
    style={{
      background: `linear-gradient(180deg, ${C.slab2}f2, ${C.slab}f2)`,
      border: `1px solid ${glow ? glow + "88" : C.edge}`,
      borderRadius: 18,
      boxShadow: `0 30px 80px #00000080${glow ? `, 0 0 60px ${glow}33` : ""}`,
      padding: 26,
      fontFamily: FONT.sans,
      color: C.ink,
      ...style,
    }}
  >
    {title && (
      <div style={{ fontSize: 15, fontWeight: 600, letterSpacing: 2.5, color: C.ember, marginBottom: 16, textTransform: "uppercase" }}>
        {title}
      </div>
    )}
    {children}
  </div>
);

export const Chip: React.FC<{ label: string; on?: number; style?: React.CSSProperties; color?: string }> = ({
  label,
  on = 0,
  style,
  color = C.ember,
}) => (
  <div
    style={{
      padding: "12px 18px",
      borderRadius: 10,
      border: `1px solid ${on > 0.5 ? color : C.edge}`,
      background: on > 0.5 ? `${color}22` : C.ground,
      color: on > 0.5 ? color : C.ink,
      fontSize: 20,
      fontWeight: 600,
      textAlign: "center",
      transform: `scale(${1 + on * 0.06 * (1 - on) * 4})`,
      boxShadow: on > 0.5 ? `0 0 24px ${color}44` : undefined,
      ...style,
    }}
  >
    {label}
  </div>
);

export const Dot: React.FC<{ color: string; size?: number; pulse?: number }> = ({ color, size = 12, pulse = 0 }) => (
  <span
    style={{
      display: "inline-block",
      width: size,
      height: size,
      borderRadius: size,
      background: color,
      boxShadow: `0 0 ${8 + pulse * 14}px ${color}`,
    }}
  />
);

/** Fades a scene's content in at the start (when no transition does it). */
export const Appear: React.FC<{ at?: number; children: React.ReactNode; y?: number; style?: React.CSSProperties }> = ({
  at = 0,
  children,
  y = 30,
  style,
}) => {
  const { f, fps } = useT();
  const p = pop(f, fps, at);
  return (
    <div style={{ opacity: interpolate(p, [0, 0.5], [0, 1], clamp), transform: `translateY(${(1 - p) * y}px)`, ...style }}>
      {children}
    </div>
  );
};
