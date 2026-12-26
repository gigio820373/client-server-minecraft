import React from "react";
import { interpolate, spring } from "remotion";
import { C } from "../config/theme";
import { clamp, rand } from "./core";

/* ---------- an invented city, drawn as a map ---------- */

const MAP_W = 1000;
const MAP_H = 700;

function riverY(x: number) {
  return 430 + Math.sin(x / 160) * 70 + Math.sin(x / 57) * 12;
}

/** A light street map of a city that does not exist (no real map tiles are shown). */
export const CityMap: React.FC<{ width: number; height: number; zoom: number; cx: number; cy: number; children?: React.ReactNode }> = ({
  width,
  height,
  zoom,
  cx,
  cy,
  children,
}) => {
  const streets: React.ReactNode[] = [];
  const blocks: React.ReactNode[] = [];
  for (let gx = -2; gx < 16; gx++) {
    for (let gy = -2; gy < 12; gy++) {
      const x = gx * 72 + (gy % 2) * 8;
      const y = gy * 66;
      const ry = riverY(x + 36);
      if (Math.abs(y + 30 - ry) < 60) continue;
      const park = rand(gx * 31 + gy * 7) > 0.86;
      blocks.push(
        <rect key={`b${gx}-${gy}`} x={x + 9} y={y + 9} width={54} height={48} rx={3} fill={park ? "#c9ddb0" : "#ddd3c6"} />,
      );
      if (!park) {
        for (let k = 0; k < 4; k++) {
          blocks.push(
            <rect
              key={`h${gx}-${gy}-${k}`}
              x={x + 12 + (k % 2) * 25}
              y={y + 12 + Math.floor(k / 2) * 22}
              width={21}
              height={18}
              fill="#cbbfb0"
            />,
          );
        }
      }
    }
  }
  for (let gx = -2; gx < 16; gx++) streets.push(<line key={`v${gx}`} x1={gx * 72 + 4} y1={-200} x2={gx * 72 + 4} y2={900} stroke="#fff" strokeWidth={7} />);
  for (let gy = -2; gy < 12; gy++) streets.push(<line key={`o${gy}`} x1={-200} y1={gy * 66 + 3} x2={1200} y2={gy * 66 + 3} stroke="#fff" strokeWidth={7} />);
  let river = "M -100 " + riverY(-100);
  for (let x = -100; x <= 1100; x += 20) river += ` L ${x} ${riverY(x)}`;
  return (
    <div style={{ width, height, overflow: "hidden", position: "relative", background: "#eee8de" }}>
      <svg
        width={width}
        height={height}
        viewBox={`${cx - MAP_W / 2 / zoom} ${cy - MAP_H / 2 / zoom} ${MAP_W / zoom} ${MAP_H / zoom}`}
        preserveAspectRatio="xMidYMid slice"
        style={{ position: "absolute", inset: 0 }}
      >
        <rect x={-300} y={-300} width={1600} height={1300} fill="#eee8de" />
        {blocks}
        {streets}
        <line x1={-200} y1={-120} x2={1200} y2={820} stroke="#f7d999" strokeWidth={13} />
        <line x1={-200} y1={-120} x2={1200} y2={820} stroke="#e8c070" strokeWidth={1} />
        <path d={river} fill="none" stroke="#a9cbe0" strokeWidth={64} strokeLinecap="round" />
        <circle cx={500} cy={260} r={40} fill="#c9ddb0" />
        {children}
      </svg>
    </div>
  );
};
export const MAP_SIZE = { w: MAP_W, h: MAP_H };

/* ---------- the same kind of city, rising in blocks ---------- */

type Cell = { kind: "water" | "road" | "park" | "building"; height: number; color: string };

const N = 15;
const TONES = ["#b9b0a4", "#a8674e", "#d6c39b", "#e4ddd2", "#8f8b86"];

function cells(): Cell[][] {
  const grid: Cell[][] = [];
  for (let r = 0; r < N; r++) {
    const row: Cell[] = [];
    for (let c = 0; c < N; c++) {
      const river = Math.abs(r - (9 + Math.sin(c / 2.4) * 1.6)) < 0.9;
      const road = c % 5 === 2 || r % 5 === 0;
      const dist = Math.hypot(r - N / 2, c - N / 2) / (N / 2);
      if (river) row.push({ kind: "water", height: 0, color: "#5f8fb0" });
      else if (road) row.push({ kind: "road", height: 0, color: "#57524c" });
      else if (rand(r * 17 + c * 3) > 0.84) row.push({ kind: "park", height: 0.6, color: "#5f8f4a" });
      else
        row.push({
          kind: "building",
          height: 1 + Math.floor(rand(r * 7 + c * 13) * 3 + (1 - dist) * 5),
          color: TONES[Math.floor(rand(r * 3 + c * 29) * TONES.length)],
        });
    }
    grid.push(row);
  }
  return grid;
}
const GRID = cells();

function shade(hex: string, k: number) {
  const n = parseInt(hex.slice(1), 16);
  const r = Math.round(((n >> 16) & 255) * k);
  const g = Math.round(((n >> 8) & 255) * k);
  const b = Math.round((n & 255) * k);
  return `rgb(${r},${g},${b})`;
}

/** An isometric block city; buildings rise from frame `start`, closest to the middle first. */
export const IsoCity: React.FC<{ size: number; frame: number; fps: number; start: number; spin?: number }> = ({ size, frame, fps, start, spin = 0 }) => {
  const tw = size / N;
  const th = tw / 2;
  const hh = tw * 0.42;
  const items: React.ReactNode[] = [];
  const order: [number, number][] = [];
  for (let r = 0; r < N; r++) for (let c = 0; c < N; c++) order.push([r, c]);
  order.sort((a, b) => a[0] + a[1] - (b[0] + b[1]));
  const ox = size / 2;
  const oy = size * 0.18;
  for (const [r, c] of order) {
    const cell = GRID[r][c];
    const x = ox + (c - r) * (tw / 2);
    const y = oy + (c + r) * (th / 2);
    const dist = Math.hypot(r - N / 2, c - N / 2);
    const grow = spring({ frame: frame - start - dist * fps * 0.06, fps, config: { damping: 12, mass: 0.6 } });
    const ground = interpolate(frame - start - dist * fps * 0.03, [0, fps * 0.3], [0, 1], clamp);
    const top = (z: number, color: string, key: string) => (
      <polygon key={key} points={`${x},${y - z} ${x + tw / 2},${y + th / 2 - z} ${x},${y + th - z} ${x - tw / 2},${y + th / 2 - z}`} fill={color} />
    );
    const groundColor = cell.kind === "building" ? "#6f9a55" : cell.color;
    items.push(<g key={`g${r}-${c}`} opacity={ground}>{top(0, cell.kind === "park" ? "#6f9a55" : groundColor, "t")}</g>);
    if (cell.kind === "building" || cell.kind === "park") {
      const z = cell.height * hh * grow;
      if (z <= 0.5) continue;
      const inset = cell.kind === "park" ? 0.25 : 0.08;
      const w2 = (tw / 2) * (1 - inset * 2);
      const h2 = (th / 2) * (1 - inset * 2);
      const cy = y + th / 2;
      const col = cell.color;
      items.push(
        <g key={`b${r}-${c}`}>
          <polygon points={`${x - w2},${cy} ${x},${cy + h2} ${x},${cy + h2 - z} ${x - w2},${cy - z}`} fill={shade(col, 0.72)} />
          <polygon points={`${x + w2},${cy} ${x},${cy + h2} ${x},${cy + h2 - z} ${x + w2},${cy - z}`} fill={shade(col, 0.55)} />
          <polygon points={`${x},${cy - h2 - z} ${x + w2},${cy - z} ${x},${cy + h2 - z} ${x - w2},${cy - z}`} fill={shade(col, 1)} />
          {cell.kind === "building" && cell.height > 3 && grow > 0.9 && (
            <line x1={x - w2 * 0.6} y1={cy - z * 0.5} x2={x - w2 * 0.6} y2={cy - z * 0.5 + 1} stroke="#ffd58a" strokeWidth={3} opacity={0.8} />
          )}
        </g>,
      );
    }
  }
  return (
    <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} style={{ overflow: "visible", transform: `rotate(${spin}deg)` }}>
      {items}
    </svg>
  );
};
