import { useEffect, useRef, useState } from "react";
import { rpc } from "./api";
import type { Area } from "./MapPicker";

interface Heights {
  /** North to south, each west to east, in metres. */
  rows: number[][];
  low: number;
  high: number;
  credit: string;
}

/** The land seen from above at an angle, drawn from back to front. */
function draw(canvas: HTMLCanvasElement, { rows, low, high }: Heights, metres: number, turn: number, exaggeration: number) {
  const context = canvas.getContext("2d");
  if (!context) return;
  const { width, height } = canvas;
  context.clearRect(0, 0, width, height);
  const size = rows.length;
  const range = Math.max(high - low, 1);
  const [cos, sin] = [Math.cos(turn), Math.sin(turn)];
  // Whatever the turn, the corners stay inside.
  const scale = Math.min(width / (size * 1.45), (height * 0.95) / (size * 0.75));
  // The same proportions as the land, so a plain looks like a plain.
  const lift = Math.min(height * 0.45, (range / metres) * size * scale * exaggeration);
  const place = (row: number, column: number) => {
    const [x, y] = [column - size / 2, row - size / 2];
    const depth = x * sin + y * cos;
    const up = ((rows[row][column] - low) / range) * lift;
    return { x: width / 2 + (x * cos - y * sin) * scale, y: height * 0.5 + lift / 2 + depth * scale * 0.5 - up, depth };
  };
  const cells: { depth: number; row: number; column: number }[] = [];
  for (let row = 0; row < size - 1; row++) {
    for (let column = 0; column < size - 1; column++) cells.push({ row, column, depth: place(row, column).depth });
  }
  cells.sort((a, b) => a.depth - b.depth);
  for (const { row, column } of cells) {
    const points = [place(row, column), place(row, column + 1), place(row + 1, column + 1), place(row + 1, column)];
    const here = rows[row][column];
    // Light from the north-west, as on paper maps.
    const slope = (rows[row + 1][column + 1] - here) / range;
    const share = (here - low) / range;
    const light = Math.max(18, Math.min(78, 34 + share * 26 - slope * 160));
    context.fillStyle = here <= 0 ? `hsl(205 45% ${light}%)` : `hsl(${105 - share * 75} ${32 - share * 14}% ${light}%)`;
    context.beginPath();
    points.forEach((p, i) => (i ? context.lineTo(p.x, p.y) : context.moveTo(p.x, p.y)));
    context.closePath();
    context.fill();
  }
}

export default function Relief({ area, multiplier }: { area: Area; multiplier: number }) {
  const [heights, setHeights] = useState<Heights | null>(null);
  const [error, setError] = useState("");
  const [turn, setTurn] = useState(0.6);
  const canvas = useRef<HTMLCanvasElement>(null);
  const key = area.map((n) => n.toFixed(5)).join();

  // Asked again only once the drawing rests.
  useEffect(() => {
    let stale = false;
    const timer = setTimeout(() => {
      rpc<Heights>("map.relief", { area }).then(
        (next) => !stale && (setHeights(next), setError("")),
        (e) => !stale && setError(String(e)),
      );
    }, 700);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [key]);

  useEffect(() => {
    if (heights && canvas.current) draw(canvas.current, heights, (area[2] - area[0]) * 111_320, turn, multiplier);
  }, [heights, turn, multiplier]);

  if (error) return <p className="text-xs text-dim">Rilievo non disponibile: {error}</p>;
  if (!heights) return <p className="text-xs text-dim">Preparo il rilievo…</p>;
  return (
    <figure className="card">
      <canvas ref={canvas} width={720} height={320} className="w-full" role="img" aria-label="Rilievo 3D della zona" />
      <label className="mt-1 flex items-center gap-2 text-xs text-dim">
        Gira
        <input type="range" min={0} max={6.28} step={0.05} value={turn} onChange={(e) => setTurn(Number(e.target.value))} className="flex-1" />
      </label>
      <figcaption className="mt-1 text-xs text-dim">
        Stima del terreno, senza edifici: da {Math.round(heights.low)} a {Math.round(heights.high)} m. Il mondo vero sarà diverso.{" "}
        {heights.credit}.
      </figcaption>
    </figure>
  );
}
