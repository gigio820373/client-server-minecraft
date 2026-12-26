import { invoke } from "@tauri-apps/api/core";
import L from "leaflet";
import "leaflet/dist/leaflet.css";
import { FormEvent, useCallback, useEffect, useRef, useState } from "react";
import { JobBar, useJob } from "./useJob";

interface Done {
  exported: string | null;
}

/** south, west, north, east */
type Area = [number, number, number, number];
type Point = [number, number];
type Tool = "move" | "area" | "spawn";

/** Arnis's own limit and warning sizes, in km². */
const MAX_KM2 = 25000;

function km2([south, west, north, east]: Area) {
  return (north - south) * 111.32 * (east - west) * 111.32 * Math.cos((((south + north) / 2) * Math.PI) / 180);
}

function inside(area: Area, [lat, lng]: Point) {
  return lat >= area[0] && lat <= area[2] && lng >= area[1] && lng <= area[3];
}

function saved(id: string): { area: Area | null; spawn: Point | null } {
  try {
    const value = JSON.parse(localStorage.getItem(`map:${id}`) ?? "null");
    if (value) return value;
  } catch {
    // Nothing kept.
  }
  return { area: null, spawn: null };
}

/** "Create from the map": draw a real place and Arnis turns it into this server's world. */
export default function MapWorld({ id, stopped }: { id: string; stopped: boolean }) {
  const [area, setArea] = useState<Area | null>(() => saved(id).area);
  const [spawn, setSpawn] = useState<Point | null>(() => saved(id).spawn);
  const [tool, setTool] = useState<Tool>("move");
  const [query, setQuery] = useState("");
  const [exportZip, setExportZip] = useState(false);
  const [accepted, setAccepted] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const holder = useRef<HTMLDivElement>(null);
  const map = useRef<L.Map | null>(null);
  const layer = useRef<L.LayerGroup | null>(null);

  const done = useCallback((result: Done) => {
    setMessage(
      "Fatto: avvia il server, comparirai nel punto di partenza." +
        (result.exported ? ` Copia per telefono e tablet: ${result.exported}` : ""),
    );
  }, []);
  const failed = useCallback((text: string) => setError(text), []);
  const { job, running, start, cancel } = useJob<Done>(done, failed);
  const link = (url: string) => () => void invoke("open_link", { url });

  useEffect(() => {
    const view = L.map(holder.current!, { boxZoom: false, attributionControl: false }).setView([41.9, 12.5], 6);
    L.tileLayer("https://tile.openstreetmap.org/{z}/{x}/{y}.png", {
      maxZoom: 19,
      referrerPolicy: "strict-origin-when-cross-origin",
    }).addTo(view);
    layer.current = L.layerGroup().addTo(view);
    map.current = view;
    const kept = saved(id).area;
    if (kept) view.fitBounds([[kept[0], kept[1]], [kept[2], kept[3]]]);
    const resize = new ResizeObserver(() => view.invalidateSize());
    resize.observe(holder.current!);
    return () => {
      resize.disconnect();
      view.remove();
    };
  }, [id]);

  useEffect(() => {
    layer.current?.clearLayers();
    if (area) L.rectangle([[area[0], area[1]], [area[2], area[3]]], { color: "#e8590c", weight: 2 }).addTo(layer.current!);
    if (spawn) L.circleMarker(spawn, { radius: 7, color: "#fff", fillColor: "#2f9e44", fillOpacity: 1 }).addTo(layer.current!);
    try {
      localStorage.setItem(`map:${id}`, JSON.stringify({ area, spawn }));
    } catch {
      // Only a convenience.
    }
  }, [id, area, spawn]);

  // Drag to draw the area; click to put the starting point.
  useEffect(() => {
    const view = map.current!;
    let from: L.LatLng | null = null;
    const wrap = (p: L.LatLng) => view.wrapLatLng(p);
    const rectangle = (a: L.LatLng, b: L.LatLng): Area => {
      const bounds = L.latLngBounds(wrap(a), wrap(b));
      return [bounds.getSouth(), bounds.getWest(), bounds.getNorth(), bounds.getEast()];
    };
    const down = (e: L.LeafletMouseEvent) => {
      from = e.latlng;
    };
    const move = (e: L.LeafletMouseEvent) => {
      if (from) setArea(rectangle(from, e.latlng));
    };
    const up = () => {
      if (!from) return;
      from = null;
      setAccepted(false);
      setTool("move");
    };
    const click = (e: L.LeafletMouseEvent) => {
      const point = wrap(e.latlng);
      setSpawn([point.lat, point.lng]);
      setTool("move");
    };
    view.getContainer().style.cursor = tool === "move" ? "" : "crosshair";
    if (tool === "area") {
      view.dragging.disable();
      view.on("mousedown", down).on("mousemove", move);
      // The button may be released outside the map.
      window.addEventListener("mouseup", up);
    }
    if (tool === "spawn") view.on("click", click);
    return () => {
      view.off("mousedown", down).off("mousemove", move).off("click", click);
      window.removeEventListener("mouseup", up);
      view.dragging.enable();
    };
  }, [tool]);

  // One search per press of Enter, as OpenStreetMap's search service asks.
  async function search(event: FormEvent) {
    event.preventDefault();
    if (!query.trim()) return;
    setError("");
    try {
      const answer = await fetch(
        `https://nominatim.openstreetmap.org/search?format=json&limit=1&accept-language=it&q=${encodeURIComponent(query)}`,
      );
      const [found] = (await answer.json()) as { boundingbox: string[] }[];
      if (!found) return setError("Nessun posto trovato.");
      const [south, north, west, east] = found.boundingbox.map(Number);
      map.current!.fitBounds([[south, west], [north, east]]);
    } catch {
      setError("Ricerca non riuscita: controlla la connessione.");
    }
  }

  const size = area ? km2(area) : 0;
  const spawnOk = !area || !spawn || inside(area, spawn);
  const warning =
    size > MAX_KM2
      ? `Troppo grande: il limite di Arnis è ${MAX_KM2} km².`
      : size > 500
        ? "Enorme: può richiedere ore, molti GB di memoria e disco, e potrebbe non riuscire."
        : size > 200
          ? "Molto grande: parecchio tempo e più di 6 GB di memoria."
          : size > 100
            ? "Zona estesa: ci vorrà un po'."
            : "";
  const tools: [Tool, string][] = [
    ["move", "Muovi"],
    ["area", "Disegna la zona"],
    ["spawn", "Punto di partenza"],
  ];

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto p-4">
      <div className="flex flex-wrap items-center gap-2">
        <form className="flex min-w-56 flex-1 gap-2" onSubmit={search}>
          <input
            className="min-w-0 flex-1 rounded border border-edge bg-slab px-3 py-1.5"
            placeholder="Cerca una città o una via"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <button className="button">Cerca</button>
        </form>
        {tools.map(([value, label]) => (
          <button key={value} className={tool === value ? "primary" : "button"} onClick={() => setTool(value)}>
            {label}
          </button>
        ))}
      </div>
      <div ref={holder} className="isolate min-h-72 flex-1 rounded border border-edge" />
      <p className="text-xs text-dim">
        © OpenStreetMap contributors.{" "}
        {tool === "area" ? "Tieni premuto e trascina." : tool === "spawn" ? "Clicca dove vuoi comparire." : ""}
      </p>
      {area && (
        <p className="text-sm">
          Zona: {size < 10 ? size.toFixed(2) : Math.round(size)} km². Partenza:{" "}
          {spawn && spawnOk ? "punto verde" : "al centro della zona"}.
          {warning && <span className="text-rust"> {warning}</span>}
        </p>
      )}
      {!spawnOk && <p className="text-sm text-rust">Il punto verde è fuori dalla zona: rimettilo dentro.</p>}
      {size > 200 && size <= MAX_KM2 && (
        <label className="text-sm">
          <input type="checkbox" checked={accepted} onChange={(e) => setAccepted(e.target.checked)} /> Ho capito, creala
          lo stesso
        </label>
      )}
      <label className="text-sm">
        <input type="checkbox" checked={exportZip} onChange={(e) => setExportZip(e.target.checked)} /> Copia .zip nei
        Download, per telefono e tablet
      </label>
      <button
        className="primary shrink-0"
        disabled={!stopped || running || !area || !spawnOk || size > MAX_KM2 || (size > 200 && !accepted)}
        onClick={() => {
          setError("");
          setMessage("");
          void start("world.fromMap", { instanceId: id, area, spawn, export: exportZip });
        }}
      >
        Crea la mappa
      </button>
      <p className="text-xs text-dim">
        {stopped ? "Puoi rifarla quando vuoi: il mondo attuale viene messo da parte, non cancellato." : "Prima ferma il server."}
      </p>
      {running && job && (
        <div className="flex items-center gap-3">
          <JobBar job={job} onCancel={cancel} />
        </div>
      )}
      {message && <p className="text-sm select-text">{message}</p>}
      {error && <p className="text-sm text-rust">{error}</p>}
      <p className="text-xs text-dim">
        Mondo generato con Arnis di Louis Erbkamm (louis-e) e collaboratori (Apache 2.0). Building data by the Arnis
        project: solo uso non commerciale.{" "}
        <button className="underline" onClick={link("https://github.com/louis-e/arnis")}>Arnis</button>{" "}
        <button className="underline" onClick={link("https://www.openstreetmap.org/copyright")}>OpenStreetMap</button>
      </p>
    </div>
  );
}
