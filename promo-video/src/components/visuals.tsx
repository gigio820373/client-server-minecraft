import React from "react";
import { interpolate } from "remotion";
import { C, FONT } from "../config/theme";
import { clamp, EASE, pop, rand, ramp, useT } from "./core";

/* ---------- terminal that types live ---------- */

export interface TermLine {
  text: string;
  color?: string;
  /** Second it starts appearing. */
  at: number;
  /** Characters per second; 0 prints the whole line at once. */
  cps?: number;
}

export const Terminal: React.FC<{
  lines: TermLine[];
  width: number;
  height: number;
  title?: string;
  fontSize?: number;
  shake?: number;
  style?: React.CSSProperties;
}> = ({ lines, width, height, title = "terminale", fontSize = 19, shake = 0, style }) => {
  const { s, f } = useT();
  const shown = lines.filter((l) => s >= l.at);
  const lineH = fontSize * 1.5;
  const visible = Math.floor((height - 70) / lineH);
  const start = Math.max(0, shown.length - visible);
  const jitter = shake ? (rand(f) - 0.5) * shake : 0;
  return (
    <div
      style={{
        width,
        height,
        background: "#0f0d0bf5",
        border: `1px solid ${C.edge}`,
        borderRadius: 16,
        boxShadow: "0 40px 100px #000a",
        overflow: "hidden",
        fontFamily: FONT.mono,
        transform: `translateX(${jitter}px)`,
        ...style,
      }}
    >
      <div style={{ height: 44, display: "flex", alignItems: "center", gap: 9, padding: "0 18px", borderBottom: `1px solid ${C.edge}`, background: C.slab }}>
        {[C.rust, C.sand, C.moss].map((c) => (
          <span key={c} style={{ width: 13, height: 13, borderRadius: 13, background: c, opacity: 0.85 }} />
        ))}
        <span style={{ marginLeft: 14, color: C.dim, fontSize: 15 }}>{title}</span>
      </div>
      <div style={{ padding: "14px 20px", fontSize, lineHeight: `${lineH}px` }}>
        {shown.slice(start).map((l, i) => {
          const n = l.cps === 0 || l.cps === undefined ? l.text.length : Math.floor((s - l.at) * l.cps);
          const typing = n < l.text.length;
          const last = i === shown.length - start - 1;
          return (
            <div key={i + start} style={{ color: l.color ?? C.ink, whiteSpace: "pre", overflow: "hidden", textOverflow: "clip" }}>
              {l.text.slice(0, n)}
              {last && (typing || Math.floor(s * 2.5) % 2 === 0) && (
                <span style={{ background: C.ember, color: C.deep, marginLeft: 1 }}>&nbsp;</span>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
};

/* ---------- animated line chart ---------- */

export const LineChart: React.FC<{
  width: number;
  height: number;
  /** Value at a point of the chart, x from 0 to 1. */
  value: (x: number) => number;
  min: number;
  max: number;
  /** How much of the line is drawn, 0 to 1. */
  progress: number;
  color: string | ((v: number) => string);
  label: string;
  unit?: string;
  threshold?: { v: number; label: string; color: string };
  decimals?: number;
  note?: string;
}> = ({ width, height, value, min, max, progress, color, label, unit = "", threshold, decimals = 1, note }) => {
  const pad = { l: 64, r: 30, t: 70, b: 40 };
  const iw = width - pad.l - pad.r;
  const ih = height - pad.t - pad.b;
  const N = 160;
  const pts: [number, number, number][] = [];
  for (let i = 0; i <= N * progress; i++) {
    const x = i / N;
    const v = value(x);
    pts.push([pad.l + x * iw, pad.t + ih - ((v - min) / (max - min)) * ih, v]);
  }
  const last = pts[pts.length - 1] ?? [pad.l, pad.t + ih, min];
  const col = typeof color === "function" ? color(last[2]) : color;
  const gid = `fill-${label.replace(/[^a-zA-Z0-9]/g, "")}-${width}`;
  const d = pts.map((p, i) => `${i ? "L" : "M"}${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ");
  const area = pts.length > 1 ? `${d} L${last[0]},${pad.t + ih} L${pad.l},${pad.t + ih} Z` : "";
  return (
    <div style={{ width, height, position: "relative", fontFamily: FONT.sans }}>
      <svg width={width} height={height} style={{ position: "absolute", inset: 0 }}>
        <defs>
          <linearGradient id={gid} x1="0" x2="0" y1="0" y2="1">
            <stop offset="0" stopColor={col} stopOpacity={0.35} />
            <stop offset="1" stopColor={col} stopOpacity={0} />
          </linearGradient>
        </defs>
        {[0, 0.25, 0.5, 0.75, 1].map((g) => (
          <line key={g} x1={pad.l} x2={pad.l + iw} y1={pad.t + ih * g} y2={pad.t + ih * g} stroke={C.edge} strokeWidth={1} />
        ))}
        {[0, 0.5, 1].map((g) => (
          <text key={g} x={pad.l - 14} y={pad.t + ih * (1 - g) + 6} fill={C.dim} fontSize={16} textAnchor="end">
            {Math.round(min + (max - min) * g)}
          </text>
        ))}
        {threshold && (
          <g>
            <line
              x1={pad.l}
              x2={pad.l + iw}
              y1={pad.t + ih - ((threshold.v - min) / (max - min)) * ih}
              y2={pad.t + ih - ((threshold.v - min) / (max - min)) * ih}
              stroke={threshold.color}
              strokeDasharray="8 8"
              strokeWidth={2}
            />
            <text x={pad.l + iw} y={pad.t + ih - ((threshold.v - min) / (max - min)) * ih - 10} fill={threshold.color} fontSize={16} textAnchor="end">
              {threshold.label}
            </text>
          </g>
        )}
        {area && <path d={area} fill={`url(#${gid})`} />}
        <path d={d} fill="none" stroke={col} strokeWidth={4} strokeLinejoin="round" strokeLinecap="round" style={{ filter: `drop-shadow(0 0 8px ${col})` }} />
        <circle cx={last[0]} cy={last[1]} r={8} fill={col} />
      </svg>
      <div style={{ position: "absolute", left: pad.l, top: 8, display: "flex", alignItems: "baseline", gap: 14 }}>
        <span style={{ color: C.dim, fontSize: 20, fontWeight: 600, letterSpacing: 2 }}>{label}</span>
        <span style={{ color: col, fontSize: 44, fontWeight: 800, fontVariantNumeric: "tabular-nums" }}>
          {last[2].toFixed(decimals)}
          <span style={{ fontSize: 22, marginLeft: 6 }}>{unit}</span>
        </span>
      </div>
      {note && <div style={{ position: "absolute", right: pad.r, top: 18, color: C.dim, fontSize: 15 }}>{note}</div>}
    </div>
  );
};

/* ---------- the Cairn desktop window ---------- */

export const AppWindow: React.FC<{
  width: number;
  height: number;
  servers?: { name: string; info: string; on: boolean }[];
  active?: number;
  children: React.ReactNode;
  sidebar?: boolean;
  style?: React.CSSProperties;
}> = ({ width, height, servers = [{ name: "Sopravvivenza", info: "paper 1.21.11", on: true }], active = 0, children, sidebar = true, style }) => (
  <div
    style={{
      width,
      height,
      display: "flex",
      background: C.ground,
      border: `1px solid ${C.edge}`,
      borderRadius: 18,
      overflow: "hidden",
      boxShadow: "0 50px 120px #000b, 0 0 0 1px #0006",
      fontFamily: FONT.sans,
      color: C.ink,
      ...style,
    }}
  >
    {sidebar && (
      <div style={{ width: 250, background: C.slab, borderRight: `1px solid ${C.edge}`, padding: "22px 16px", display: "flex", flexDirection: "column", gap: 12 }}>
        <div style={{ color: C.ember, fontWeight: 700, fontSize: 24, marginBottom: 10 }}>Cairn</div>
        <div style={{ background: C.ember, color: C.deep, borderRadius: 9, padding: "11px 0", textAlign: "center", fontWeight: 600, fontSize: 16 }}>Nuovo stack</div>
        {["Importa modpack", "Telegram e Discord"].map((b) => (
          <div key={b} style={{ border: `1px solid ${C.edge}`, borderRadius: 9, padding: "10px 0", textAlign: "center", fontSize: 15 }}>
            {b}
          </div>
        ))}
        <div style={{ marginTop: 14 }}>
          {servers.map((sv, i) => (
            <div key={sv.name} style={{ display: "flex", gap: 10, alignItems: "center", padding: "9px 8px", borderRadius: 8, background: i === active ? C.ground : undefined }}>
              <span style={{ width: 9, height: 9, borderRadius: 9, background: sv.on ? C.moss : C.dim }} />
              <div>
                <div style={{ fontSize: 15 }}>{sv.name}</div>
                <div style={{ fontSize: 12, color: C.dim }}>{sv.info}</div>
              </div>
            </div>
          ))}
        </div>
      </div>
    )}
    <div style={{ flex: 1, position: "relative", overflow: "hidden" }}>{children}</div>
  </div>
);

/** The tab bar of a server page. */
export const Tabs: React.FC<{ tabs: string[]; active: number }> = ({ tabs, active }) => (
  <div style={{ display: "flex", gap: 8, padding: "14px 18px", borderBottom: `1px solid ${C.edge}` }}>
    {tabs.map((t, i) => (
      <div
        key={t}
        style={{
          padding: "7px 14px",
          borderRadius: 8,
          fontSize: 14,
          border: `1px solid ${i === active ? C.ember : C.edge}`,
          color: i === active ? C.ember : C.ink,
          background: i === active ? `${C.ember}1c` : undefined,
        }}
      >
        {t}
      </div>
    ))}
  </div>
);

/* ---------- the stacked stones of the logo ---------- */

export const Stones: React.FC<{ size: number; progress: number[]; glow?: number }> = ({ size, progress, glow = 0 }) => {
  const stones = [
    { w: 1, h: 0.3, y: 0.68 },
    { w: 0.74, h: 0.26, y: 0.42 },
    { w: 0.48, h: 0.22, y: 0.2 },
  ];
  return (
    <svg width={size} height={size} viewBox="0 0 1 1" style={{ overflow: "visible", filter: glow ? `drop-shadow(0 0 ${glow * size * 0.08}px ${C.ember})` : undefined }}>
      <defs>
        <linearGradient id="stone" x1="0" x2="0" y1="0" y2="1">
          <stop offset="0" stopColor={C.emberHot} />
          <stop offset="1" stopColor="#b8732f" />
        </linearGradient>
      </defs>
      {stones.map((st, i) => {
        const p = progress[i] ?? 1;
        const drop = (1 - p) * -0.6;
        return (
          <ellipse
            key={i}
            cx={0.5}
            cy={st.y + st.h / 2 + drop}
            rx={(st.w / 2) * 0.92}
            ry={st.h / 2}
            fill="url(#stone)"
            opacity={Math.min(1, p * 2)}
            stroke={C.deep}
            strokeWidth={0.012}
          />
        );
      })}
    </svg>
  );
};

/* ---------- phone ---------- */

export const Phone: React.FC<{ width: number; children: React.ReactNode; style?: React.CSSProperties }> = ({ width, children, style }) => (
  <div
    style={{
      width,
      height: width * 2.05,
      borderRadius: width * 0.14,
      background: "#0a0908",
      border: `3px solid ${C.edge}`,
      boxShadow: "0 40px 100px #000c",
      padding: width * 0.045,
      ...style,
    }}
  >
    <div style={{ width: "100%", height: "100%", borderRadius: width * 0.1, background: C.ground, overflow: "hidden", position: "relative", fontFamily: FONT.sans, color: C.ink }}>
      <div style={{ position: "absolute", top: 12, left: "50%", width: width * 0.28, height: 22, marginLeft: -width * 0.14, borderRadius: 20, background: "#000" }} />
      {children}
    </div>
  </div>
);

/* ---------- mouse pointer ---------- */

export const Pointer: React.FC<{ x: number; y: number; down?: boolean }> = ({ x, y, down }) => (
  <svg width={34} height={34} viewBox="0 0 24 24" style={{ position: "absolute", left: x, top: y, transform: `scale(${down ? 0.88 : 1})`, filter: "drop-shadow(0 3px 6px #000a)", zIndex: 10 }}>
    <path d="M3 2 L3 19 L7.5 15 L10.5 22 L13.5 20.7 L10.6 14 L17 14 Z" fill="#fff" stroke="#111" strokeWidth={1.2} />
  </svg>
);

/* ---------- simple line icons (no emoji: they depend on the fonts installed) ---------- */

export const Icon: React.FC<{ name: string; size?: number; color?: string }> = ({ name, size = 28, color = C.ember }) => {
  const p = { fill: "none", stroke: color, strokeWidth: 2, strokeLinecap: "round" as const, strokeLinejoin: "round" as const };
  const shapes: Record<string, React.ReactNode> = {
    cpu: (<><rect x="6" y="6" width="12" height="12" rx="2" {...p} /><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3" {...p} /></>),
    ram: (<><rect x="2" y="7" width="20" height="10" rx="2" {...p} /><path d="M6 11v2M10 11v2M14 11v2M18 11v2" {...p} /></>),
    disk: (<><rect x="3" y="4" width="18" height="16" rx="3" {...p} /><circle cx="12" cy="12" r="3" {...p} /></>),
    lock: (<><rect x="5" y="11" width="14" height="10" rx="2" {...p} /><path d="M8 11V8a4 4 0 0 1 8 0v3" {...p} /></>),
    check: <path d="M5 12l5 5 9-10" {...p} />,
    leaf: <path d="M5 19c0-9 6-14 15-14 0 9-5 15-14 15M5 19l7-7" {...p} />,
    axe: (<><path d="M14 4l6 6-4 1-3-3z" {...p} /><path d="M13 8L4 20" {...p} /></>),
    cow: (<><rect x="4" y="8" width="16" height="10" rx="3" {...p} /><path d="M6 8L4 4M18 8l2-4" {...p} /></>),
    shield: <path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z" {...p} />,
    wifi: (<><path d="M2 9a15 15 0 0 1 20 0M5 13a10 10 0 0 1 14 0M8.5 16.5a5 5 0 0 1 7 0" {...p} /><circle cx="12" cy="20" r="1" fill={color} /></>),
    globe: (<><circle cx="12" cy="12" r="9" {...p} /><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18" {...p} /></>),
    phone: (<><rect x="7" y="2" width="10" height="20" rx="2" {...p} /><path d="M11 18h2" {...p} /></>),
    pad: (<><rect x="3" y="7" width="18" height="10" rx="4" {...p} /><path d="M7 12h3M8.5 10.5v3M15 11h.01M17 13h.01" {...p} /></>),
    chat: <path d="M4 5h16v11H9l-5 4z" {...p} />,
    bolt: <path d="M13 2L4 14h7l-1 8 9-12h-7z" {...p} />,
    map: <path d="M3 6l6-2 6 2 6-2v14l-6 2-6-2-6 2zM9 4v14M15 6v14" {...p} />,
    pin: (<><path d="M12 22s7-7 7-12a7 7 0 0 0-14 0c0 5 7 12 7 12z" {...p} /><circle cx="12" cy="10" r="2.5" {...p} /></>),
    clock: (<><circle cx="12" cy="12" r="9" {...p} /><path d="M12 7v5l3 2" {...p} /></>),
    code: <path d="M8 7l-5 5 5 5M16 7l5 5-5 5M14 4l-4 16" {...p} />,
    box: (<><path d="M3 7l9-4 9 4-9 4z" {...p} /><path d="M3 7v10l9 4 9-4V7M12 11v10" {...p} /></>),
    heart: <path d="M12 20s-8-5-8-11a4.5 4.5 0 0 1 8-2.8A4.5 4.5 0 0 1 20 9c0 6-8 11-8 11z" {...p} />,
    restore: (<><path d="M3 12a9 9 0 1 0 3-6.7L3 8" {...p} /><path d="M3 3v5h5" {...p} /></>),
  };
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" style={{ flexShrink: 0 }}>
      {shapes[name]}
    </svg>
  );
};

/* ---------- a counting number ---------- */

export const Count: React.FC<{ to: number; from?: number; at: number; dur?: number; decimals?: number; suffix?: string }> = ({
  to,
  from = 0,
  at,
  dur = 1.2,
  decimals = 0,
  suffix = "",
}) => {
  const { s } = useT();
  const v = interpolate(ramp(s, at, at + dur, EASE), [0, 1], [from, to], clamp);
  return (
    <span style={{ fontVariantNumeric: "tabular-nums" }}>
      {v.toFixed(decimals)}
      {suffix}
    </span>
  );
};

/** A progress bar with a label. */
export const Bar: React.FC<{ label: string; value: number; color?: string; right?: string; width: number }> = ({
  label,
  value,
  color = C.ember,
  right,
  width,
}) => (
  <div style={{ width, fontFamily: FONT.sans }}>
    <div style={{ display: "flex", justifyContent: "space-between", fontSize: 17, color: C.dim, marginBottom: 7 }}>
      <span>{label}</span>
      <span style={{ color: C.ink, fontVariantNumeric: "tabular-nums" }}>{right}</span>
    </div>
    <div style={{ height: 9, background: C.edge, borderRadius: 9 }}>
      <div style={{ height: "100%", width: `${Math.max(0, Math.min(1, value)) * 100}%`, background: color, borderRadius: 9, boxShadow: `0 0 12px ${color}88` }} />
    </div>
  </div>
);

export { pop };
