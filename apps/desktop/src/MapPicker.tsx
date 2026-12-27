import L from "leaflet";
import "leaflet/dist/leaflet.css";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { rpc } from "./api";

/** south, west, north, east */
export type Area = [number, number, number, number];
/** latitude, longitude */
export type Point = [number, number];
type Tool = "move" | "rectangle" | "shape" | "spawn";

export interface Drawing {
  area: Area | null;
  /** An outline used instead of the rectangle. */
  shape: Point[] | null;
  spawn: Point | null;
}

interface Place {
  name: string;
  bounds: Area;
}

const corners = ([s, w, n, e]: Area): L.LatLngBoundsExpression => [
  [s, w],
  [n, e],
];

/** Pictures come from the engine, which keeps them and says who is asking. */
const Pictures = L.GridLayer.extend({
  createTile(at: L.Coords, done: L.DoneCallback) {
    const image = document.createElement("img");
    image.alt = "";
    rpc<string>("map.tile", { z: at.z, x: at.x, y: at.y }).then(
      (source) => {
        image.src = source;
        done(undefined, image);
      },
      (error) => done(new Error(String(error)), image),
    );
    return image;
  },
}) as unknown as new (options: L.GridLayerOptions) => L.GridLayer;

const handle = (round: boolean) =>
  L.divIcon({ className: "", iconSize: [14, 14], html: `<div class="map-handle${round ? " rounded-full" : ""}"></div>` });

/** A map on which to choose where the world is taken from. */
export default function MapPicker({
  value,
  onChange,
  built = [],
  shapes = true,
  credit,
}: {
  value: Drawing;
  onChange: (next: Drawing) => void;
  /** Areas a project already has. */
  built?: Area[];
  shapes?: boolean;
  credit: string;
}) {
  const [tool, setTool] = useState<Tool>("move");
  const [words, setWords] = useState("");
  const [places, setPlaces] = useState<Place[]>([]);
  const [error, setError] = useState("");
  const holder = useRef<HTMLDivElement>(null);
  const map = useRef<L.Map | null>(null);
  const layer = useRef<L.LayerGroup | null>(null);
  const latest = useRef({ value, onChange });
  latest.current = { value, onChange };
  const change = (next: Partial<Drawing>) => latest.current.onChange({ ...latest.current.value, ...next });

  useEffect(() => {
    const view = L.map(holder.current!, { boxZoom: false, attributionControl: false, doubleClickZoom: false }).setView([41.9, 12.5], 6);
    const pictures = new Pictures({ maxZoom: 19 });
    pictures.on("tileerror", () => setError("La mappa non risponde: controlla la connessione."));
    pictures.on("tileload", () => setError(""));
    pictures.addTo(view);
    layer.current = L.layerGroup().addTo(view);
    map.current = view;
    const { area } = latest.current.value;
    if (area) view.fitBounds(corners(area));
    const resize = new ResizeObserver(() => view.invalidateSize());
    resize.observe(holder.current!);
    return () => {
      resize.disconnect();
      view.remove();
    };
  }, []);

  // The drawing, with handles to correct it.
  useEffect(() => {
    const group = layer.current!;
    group.clearLayers();
    const { area, shape, spawn } = value;
    for (const old of built) L.rectangle(corners(old), { color: "#93c782", weight: 1, interactive: false }).addTo(group);
    const style = { color: "#e8590c", weight: 2, interactive: false };
    if (shape) {
      (shape.length > 2 ? L.polygon(shape, style) : L.polyline(shape, style)).addTo(group);
      shape.forEach((point, i) => {
        L.marker(point, { icon: handle(true), draggable: true, keyboard: false })
          .on("dragend", (e) => {
            const { lat, lng } = (e.target as L.Marker).getLatLng();
            change({ shape: shape.map((p, j) => (i === j ? [lat, lng] : p)) });
          })
          .on("contextmenu", () => shape.length > 3 && change({ shape: shape.filter((_, j) => i !== j) }))
          .addTo(group);
      });
    } else if (area) {
      L.rectangle(corners(area), style).addTo(group);
      const [s, w, n, e] = area;
      const grips: [number, number, 0 | 2, 1 | 3][] = [
        [s, w, 0, 1],
        [s, e, 0, 3],
        [n, w, 2, 1],
        [n, e, 2, 3],
      ];
      for (const [lat, lng, row, column] of grips) {
        L.marker([lat, lng], { icon: handle(false), draggable: true, keyboard: false })
          .on("dragend", (event) => {
            const at = (event.target as L.Marker).getLatLng();
            const next = [...area] as Area;
            next[row] = at.lat;
            next[column] = at.lng;
            change({ area: ordered(next) });
          })
          .addTo(group);
      }
    }
    if (spawn) {
      L.circleMarker(spawn, { radius: 7, color: "#fff", fillColor: "#2f9e44", fillOpacity: 1, interactive: false }).addTo(group);
    }
  }, [value, built]);

  useEffect(() => {
    const view = map.current!;
    let from: L.LatLng | null = null;
    const down = (e: L.LeafletMouseEvent) => {
      from = view.wrapLatLng(e.latlng);
    };
    const move = (e: L.LeafletMouseEvent) => {
      if (!from) return;
      const to = view.wrapLatLng(e.latlng);
      change({ area: ordered([from.lat, from.lng, to.lat, to.lng]), shape: null });
    };
    const up = () => {
      if (from) setTool("move");
      from = null;
    };
    const click = (e: L.LeafletMouseEvent) => {
      const { lat, lng } = view.wrapLatLng(e.latlng);
      if (tool === "spawn") {
        change({ spawn: [lat, lng] });
        setTool("move");
      } else {
        change({ shape: [...(latest.current.value.shape ?? []), [lat, lng]] });
      }
    };
    const finish = () => setTool("move");
    view.getContainer().style.cursor = tool === "move" ? "" : "crosshair";
    if (tool === "rectangle") {
      view.dragging.disable();
      view.on("mousedown", down).on("mousemove", move);
      // The button may be released outside the map.
      window.addEventListener("mouseup", up);
    }
    if (tool === "spawn" || tool === "shape") view.on("click", click);
    if (tool === "shape") view.on("dblclick", finish);
    return () => {
      view.off("mousedown", down).off("mousemove", move).off("click", click).off("dblclick", finish);
      window.removeEventListener("mouseup", up);
      view.dragging.enable();
    };
  }, [tool]);

  // One World projects take rectangles only: an outline in progress goes away.
  useEffect(() => {
    if (shapes) return;
    setTool((now) => (now === "shape" ? "move" : now));
    if (latest.current.value.shape) change({ shape: null });
  }, [shapes]);

  // One search per press of Enter: suggestions while typing are not allowed.
  async function search(event: FormEvent) {
    event.preventDefault();
    if (words.trim().length < 2) return;
    setError("");
    try {
      const found = await rpc<Place[]>("map.search", { words });
      setPlaces(found.length > 1 ? found : []);
      if (found.length) map.current!.fitBounds(corners(found[0].bounds));
      else setError("Nessun posto trovato.");
    } catch (e) {
      setError(String(e));
    }
  }

  const tools: [Tool, string][] = [
    ["move", "Muovi"],
    ["rectangle", "Rettangolo"],
    ["shape", "Forma libera"],
    ["spawn", "Punto di partenza"],
  ];
  const help: Record<Tool, string> = {
    move: value.shape || value.area ? "Trascina i punti arancioni per correggere la zona." : "",
    rectangle: "Tieni premuto e trascina.",
    shape: "Un clic per ogni angolo, doppio clic per finire. Tasto destro su un punto per toglierlo.",
    spawn: "Clicca dove vuoi comparire.",
  };

  return (
    <div className="flex min-h-0 flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <form className="flex min-w-56 flex-1 gap-2" onSubmit={search}>
          <input
            className="field min-w-0 flex-1"
            placeholder="Cerca una città, una via o un luogo"
            aria-label="Cerca un posto"
            value={words}
            onChange={(e) => setWords(e.target.value)}
          />
          <button className="button">Cerca</button>
        </form>
        {tools
          .filter(([id]) => shapes || id !== "shape")
          .map(([id, label]) => (
            <button
              key={id}
              type="button"
              aria-pressed={tool === id}
              className={tool === id ? "primary" : "button"}
              onClick={() => {
                if (id === "shape") change({ shape: null, area: null });
                setTool(id);
              }}
            >
              {label}
            </button>
          ))}
      </div>
      {places.length > 0 && (
        <ul className="card max-h-36 overflow-y-auto p-1!" aria-label="Posti trovati">
          {places.map((place) => (
            <li key={place.name}>
              <button
                className="w-full rounded-lg px-2 py-1 text-left text-xs hover:bg-raised"
                onClick={() => {
                  map.current!.fitBounds(corners(place.bounds));
                  setPlaces([]);
                }}
              >
                {place.name}
              </button>
            </li>
          ))}
        </ul>
      )}
      <div ref={holder} className="isolate h-[46vh] min-h-64 overflow-hidden rounded-xl border border-edge" />
      <p className="text-xs text-dim">
        {credit}. {help[tool]}
        {error && <span className="text-rust"> {error}</span>}
      </p>
    </div>
  );
}

function ordered([a, b, c, d]: Area): Area {
  return [Math.min(a, c), Math.min(b, d), Math.max(a, c), Math.max(b, d)];
}

export function boundsOf(shape: Point[]): Area {
  const lat = shape.map((p) => p[0]);
  const lng = shape.map((p) => p[1]);
  return [Math.min(...lat), Math.min(...lng), Math.max(...lat), Math.max(...lng)];
}
