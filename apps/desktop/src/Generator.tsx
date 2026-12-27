import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { rpc } from "./api";
import { recall, remember } from "./format";
import MapOptions, { type MapSetting, type Values } from "./MapOptions";
import MapPicker, { boundsOf, type Area, type Drawing, type Point } from "./MapPicker";
import LiveWorld from "./LiveWorld";
import Relief from "./Relief";
import type { Instance } from "./types";
import { JobBar, useJob } from "./useJob";
import type { World } from "./Worlds";

interface Profile {
  id?: string;
  name: string;
  about?: string;
  settings: Values;
  builtIn?: boolean;
}

interface Options {
  version: string;
  settings: MapSetting[];
  profiles: Profile[];
  credits: string;
  services: { credit: string };
  hasMapillaryToken: boolean;
}

interface Request {
  area?: Area | null;
  shapes?: Point[][];
  spawn?: Point | null;
  settings: Values;
  name: string;
  project: boolean;
  worldId?: string | null;
}

interface Saved {
  id: string;
  name: string;
  updatedAt: number;
  request: Request;
}

interface Check {
  km2: number;
  blocks: [number, number];
  warnings: string[];
  sources: string[];
}

interface Done {
  worldId: string;
  exported: string | null;
  /** The version replaced, now in the trash. */
  kept: string | null;
  problem: string | null;
  damaged: string[];
}

const EMPTY: Drawing = { area: null, shape: null, spawn: null };
const link = (url: string) => () => void invoke("open_link", { url });

/** A real place, chosen on a map, becomes a Minecraft world. */
export default function Generator({ instances, onBuilt }: { instances: Instance[]; onBuilt: (id: string) => Promise<void> }) {
  const [options, setOptions] = useState<Options | null>(null);
  const [drawing, setDrawing] = useState<Drawing>(EMPTY);
  const [values, setValues] = useState<Values>({});
  const [name, setName] = useState("");
  const [project, setProject] = useState(false);
  const [growing, setGrowing] = useState("");
  const [server, setServer] = useState("");
  const [exportZip, setExportZip] = useState(false);
  const [advanced, setAdvanced] = useState(() => recall("map:advanced") === "1");
  const [relief, setRelief] = useState(false);
  const [accepted, setAccepted] = useState(false);
  const [check, setCheck] = useState<Check | null>(null);
  const [problem, setProblem] = useState("");
  const [saved, setSaved] = useState<Saved[]>([]);
  const [opened, setOpened] = useState("");
  const [projects, setProjects] = useState<World[]>([]);
  const [token, setToken] = useState("");
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  /** The request that would change existing land: consent is for that one only. */
  const [asked, setAsked] = useState("");
  const sentKey = useRef("");

  const load = useCallback(async () => {
    try {
      const [next, drawings, worlds] = await Promise.all([
        rpc<Options>("map.options"),
        rpc<Saved[]>("map.drawings"),
        rpc<World[]>("world.list"),
      ]);
      setOptions(next);
      setSaved(drawings);
      setProjects(worlds.filter((w) => w.areas && !w.trashedAt));
    } catch (e) {
      setError(String(e));
    }
  }, []);
  useEffect(() => void load(), [load]);

  const done = useCallback(
    (result: Done) => {
      setAsked("");
      setMessage(
        ["Fatto: il mondo è in \"I miei mondi\".", result.kept && `La versione di prima è nel cestino: ${result.kept}.`, result.exported && `Copia .zip: ${result.exported}`].filter(Boolean).join(" "),
      );
      if (result.problem) setError(`Il mondo è pronto, ma: ${result.problem}`);
      void load();
    },
    [load],
  );
  const failed = useCallback((text: string) => {
    setAsked(text.includes("chunk già esistenti") ? sentKey.current : "");
    setError(text);
  }, []);
  const { job, running, start, cancel } = useJob<Done>(done, failed);

  const ready = !!drawing.shape || !!drawing.area;
  const request: Request & { instanceId?: string; export?: boolean } = {
    area: drawing.shape ? undefined : drawing.area,
    shapes: drawing.shape ? [drawing.shape] : [],
    spawn: drawing.spawn,
    settings: values,
    name,
    project: project && !growing,
    worldId: growing || undefined,
  };
  const key = JSON.stringify(request);

  // The estimate follows every change, a moment later.
  useEffect(() => {
    if (!ready) return setCheck(null);
    let stale = false;
    const timer = setTimeout(() => {
      rpc<Check>("map.check", request).then(
        (next) => !stale && (setCheck(next), setProblem("")),
        (e) => !stale && (setCheck(null), setProblem(String(e))),
      );
    }, 300);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [key, ready]);

  const current = projects.find((p) => p.id === growing);
  const built = useMemo(() => (current?.areas ?? []).map((a) => a.area), [current]);
  // Consent is for this size, not for the next one.
  const size = check?.blocks.join();
  useEffect(() => setAccepted(false), [size]);
  const heavy = (check?.blocks[0] ?? 0) * (check?.blocks[1] ?? 0) > 200e6;
  const bounds = drawing.shape && drawing.shape.length > 2 ? boundsOf(drawing.shape) : drawing.area;
  const multiplier = typeof values["height-multiplier"] === "number" ? values["height-multiplier"] : 1;

  function generate(overwrite: boolean) {
    setError("");
    setMessage("");
    setAsked("");
    sentKey.current = key;
    void start("map.generate", { ...request, instanceId: growing ? undefined : server || undefined, export: exportZip, overwrite });
  }

  async function act(work: () => Promise<unknown>) {
    setError("");
    try {
      await work();
      await load();
    } catch (e) {
      setError(String(e));
    }
  }

  function open(item: Saved) {
    const { request: r } = item;
    setOpened(item.id);
    setName(item.name);
    setDrawing({ area: r.area ?? null, shape: r.shapes?.[0] ?? null, spawn: r.spawn ?? null });
    setValues(r.settings);
    setProject(r.project);
    setGrowing(projects.some((p) => p.id === r.worldId) ? r.worldId! : "");
  }

  /** Somebody else's profile is only text: the engine checks it. */
  async function importProfile(file: File) {
    const profile = JSON.parse(await file.text()) as Profile;
    await rpc("map.saveProfile", { name: profile.name, settings: profile.settings });
    setValues(profile.settings);
  }

  function exportProfile() {
    const text = JSON.stringify({ name: name || "Il mio profilo", settings: values }, null, 2);
    const anchor = document.createElement("a");
    anchor.href = URL.createObjectURL(new Blob([text], { type: "application/json" }));
    anchor.download = `${(name || "profilo").replace(/[^\p{L}\p{N} _-]/gu, "_")}.json`;
    anchor.click();
    URL.revokeObjectURL(anchor.href);
  }

  if (!options) return <p className="p-5 text-sm text-dim">{error || "Carico…"}</p>;
  const usable = instances.filter((i) => i.server);

  return (
    <div className="page">
      <div className="mb-3 max-w-5xl! space-y-3">
        {saved.length > 0 && (
          <div className="flex flex-wrap items-center gap-2">
            <select className="field" aria-label="Zone salvate" value={opened} onChange={(e) => {
              const item = saved.find((s) => s.id === e.target.value);
              if (item) open(item);
              else setOpened("");
            }}>
              <option value="">Zone salvate…</option>
              {saved.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
            {opened && (
              <button className="ghost" onClick={() => void act(async () => {
                await rpc("map.delete", { id: opened });
                setOpened("");
              })}>
                Dimentica questa zona
              </button>
            )}
          </div>
        )}
        <MapPicker value={drawing} onChange={setDrawing} built={built} shapes={!project && !growing} credit={options.services.credit} />
        {advanced && <Coordinates drawing={drawing} onChange={setDrawing} />}
        {check && (
          <div className="text-sm" aria-live="polite">
            <p>
              Zona di {check.km2 < 10 ? check.km2.toFixed(2) : Math.round(check.km2)} km²: circa{" "}
              {check.blocks[0].toLocaleString("it-IT")} × {check.blocks[1].toLocaleString("it-IT")} blocchi. È una stima.
            </p>
            {check.warnings.map((w) => (
              <p key={w} className="text-sand">
                {w}
              </p>
            ))}
          </div>
        )}
        {problem && <p className="text-sm text-rust">{problem}</p>}
        {bounds && (
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={relief} onChange={(e) => setRelief(e.target.checked)} />
            Mostra il rilievo 3D del terreno
          </label>
        )}
        {bounds && relief && <Relief area={bounds} multiplier={multiplier} />}
      </div>

      <section className="mb-3 max-w-5xl! space-y-3">
        <div className="flex flex-wrap items-center gap-2">
          <h3 className="mr-auto text-base font-semibold">Come lo vuoi</h3>
          <label className="flex items-center gap-2 text-xs text-dim">
            <input
              type="checkbox"
              checked={advanced}
              onChange={(e) => {
                setAdvanced(e.target.checked);
                remember("map:advanced", e.target.checked ? "1" : "0");
              }}
            />
            Opzioni avanzate
          </label>
        </div>
        <div className="flex flex-wrap gap-2">
          <button className="button" onClick={() => setValues({})}>
            Normale
          </button>
          {options.profiles.map((p) => (
            <span key={p.id ?? p.name} className="inline-flex">
              <button className="button" title={p.about} onClick={() => setValues(p.settings)}>
                {p.name}
              </button>
              {p.id && (
                <button className="ghost px-2!" aria-label={`Elimina il profilo ${p.name}`} onClick={() => void act(() => rpc("map.deleteProfile", { id: p.id }))}>
                  ×
                </button>
              )}
            </span>
          ))}
        </div>
        <MapOptions settings={options.settings} values={values} onChange={setValues} advanced={advanced} project={project || !!growing} growing={!!growing} />
        {values["mapillary-facades"] === true && !options.hasMapillaryToken && (
          <form className="flex flex-wrap gap-2" onSubmit={(e) => {
            e.preventDefault();
            void act(() => rpc("map.setToken", { key: token }));
            setToken("");
          }}>
            <input className="field flex-1" type="password" placeholder="Il tuo token di Mapillary" value={token} onChange={(e) => setToken(e.target.value)} />
            <button className="button">Salva il token</button>
          </form>
        )}
        <div className="flex flex-wrap items-center gap-2 text-xs">
          <button className="ghost" disabled={!name.trim()} onClick={() => void act(() => rpc("map.saveProfile", { name, settings: values }))}>
            Salva come profilo
          </button>
          <button className="ghost" onClick={exportProfile}>
            Esporta profilo
          </button>
          <label className="ghost">
            Importa profilo
            <input type="file" accept=".json" className="sr-only" onChange={(e) => {
              const file = e.target.files?.[0];
              if (file) void act(() => importProfile(file));
              e.target.value = "";
            }} />
          </label>
        </div>
      </section>

      <section className="card mb-3 max-w-5xl! space-y-3">
        <div className="flex flex-wrap gap-3">
          <label className="min-w-48 flex-1">
            Nome
            <input className="field mt-1 w-full" value={name} placeholder="Come si chiama questo mondo" onChange={(e) => setName(e.target.value)} />
          </label>
          <label className="min-w-48 flex-1">
            Che mondo è
            <select className="field mt-1 w-full" value={growing || (project ? "new" : "")} onChange={(e) => {
              const v = e.target.value;
              setProject(v === "new");
              setGrowing(v === "new" ? "" : v);
              if (v) setDrawing((d) => ({ ...d, shape: null, area: d.shape ? boundsOf(d.shape) : d.area }));
            }}>
              <option value="">Un mondo solo</option>
              <option value="new">Nuovo progetto One World, da ampliare quando vuoi</option>
              {projects.map((p) => (
                <option key={p.id} value={p.id}>
                  Aggiungi a: {p.name}
                </option>
              ))}
            </select>
          </label>
          {!growing && (
            <label className="min-w-48 flex-1">
              Mettilo in
              <select className="field mt-1 w-full" value={server} onChange={(e) => setServer(e.target.value)}>
                <option value="">I miei mondi, per ora</option>
                {usable.map((i) => (
                  <option key={i.id} value={i.id}>
                    {i.name} ({i.server!.version})
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={exportZip} onChange={(e) => setExportZip(e.target.checked)} />
          Anche una copia .zip nei Download, per telefono e tablet
        </label>
        {heavy && (
          <label className="flex items-center gap-2 text-sand">
            <input type="checkbox" checked={accepted} onChange={(e) => setAccepted(e.target.checked)} />
            Ho capito che è molto grande, crealo lo stesso
          </label>
        )}
        <div className="flex flex-wrap gap-2">
          <button className="primary" disabled={!check || running || (heavy && !accepted)} onClick={() => generate(false)}>
            {growing ? "Aggiungi la zona" : "Crea il mondo"}
          </button>
          <button className="button" disabled={!name.trim()} onClick={() => void act(async () => {
            // Another name is another zone: the one opened before stays as it was.
            const same = saved.find((s) => s.id === opened)?.name === name.trim();
            const { id } = await rpc<{ id: string }>("map.save", { id: same ? opened : "", name, request });
            setOpened(id);
          })}>
            Salva la zona
          </button>
        </div>
        <p className="text-xs text-dim">
          {growing
            ? "Si lavora su una copia: se la zona nuova cambiasse terreno già esistente, Cairn te lo chiede prima."
            : server
              ? "Alla fine il server deve essere fermo. Il mondo che ha adesso va in \"I miei mondi\", non si perde."
              : "Cambiare un'opzione non modifica i mondi già creati: vale per il prossimo."}
        </p>
        {running && job && (
          <div className="flex items-center gap-3">
            <JobBar job={job} onCancel={cancel} />
          </div>
        )}
        {message && <p className="text-moss select-text">{message}</p>}
        {error && <p className="text-rust select-text">{error}</p>}
        {asked === key && !running && (
          <button className="button text-rust" disabled={heavy && !accepted} onClick={() => generate(true)}>
            Sostituisci quel terreno in {current?.name}, costruzioni comprese
          </button>
        )}
      </section>

      <LiveWorld start={{ area: bounds, spawn: drawing.spawn }} settings={values} projects={projects} onBuilt={onBuilt} />

      <details className="max-w-5xl! text-xs text-dim">
        <summary>Crediti e licenze</summary>
        <p className="mt-2 whitespace-pre-line select-text">{options.credits}</p>
        {check && <p>Fonti di questa zona: {check.sources.join(", ")}.</p>}
        <p className="mt-1">
          <button className="underline" onClick={link("https://github.com/louis-e/arnis")}>Arnis {options.version}</button>{" · "}
          <button className="underline" onClick={link("https://www.openstreetmap.org/copyright")}>OpenStreetMap</button>{" · "}
          <button className="underline" onClick={link("https://www.openstreetmap.org/fixthemap")}>Segnala un errore della mappa</button>{" · "}
          <button className="underline" onClick={link("https://tiles.arnisproject.com/entries/v1/TERMS.txt")}>Condizioni dei dati sugli edifici</button>
        </p>
      </details>
    </div>
  );
}

/** The same area, in numbers. */
function Coordinates({ drawing, onChange }: { drawing: Drawing; onChange: (next: Drawing) => void }) {
  const area = drawing.area ?? ([0, 0, 0, 0] as Area);
  const names = ["Sud", "Ovest", "Nord", "Est"];
  if (drawing.shape) return null;
  return (
    <div className="flex flex-wrap gap-2">
      {names.map((label, i) => (
        <label key={label} className="text-xs text-dim">
          {label}
          <input
            type="number"
            step="any"
            className="field mt-1 block w-32 py-1!"
            value={drawing.area ? Number(area[i].toFixed(6)) : ""}
            onChange={(e) => {
              const next = [...area] as Area;
              next[i] = Number(e.target.value);
              onChange({ ...drawing, area: next });
            }}
          />
        </label>
      ))}
    </div>
  );
}
