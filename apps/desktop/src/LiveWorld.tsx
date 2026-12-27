import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { rpc } from "./api";
import type { Values } from "./MapOptions";
import type { Area, Point } from "./MapPicker";
import { JobBar, useJob } from "./useJob";
import type { World } from "./Worlds";

/** Arnis builds the land while you walk on it, on a Vanilla server of its own. */
export default function LiveWorld({
  start: from,
  settings,
  projects,
  onBuilt,
}: {
  start: { area: Area | null; spawn: Point | null };
  settings: Values;
  projects: World[];
  onBuilt: (id: string) => Promise<void>;
}) {
  const [name, setName] = useState("");
  const [project, setProject] = useState("");
  const [versions, setVersions] = useState<string[]>([]);
  const [version, setVersion] = useState("");
  const [distance, setDistance] = useState(12);
  const [port, setPort] = useState(25565);
  const [lan, setLan] = useState(false);
  const [eula, setEula] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    rpc<string[]>("catalog.versions", { provider: "vanilla" }).then((all) => {
      const names = all.filter((v) => /^\d+(\.\d+)+$/.test(v));
      setVersions(names);
      setVersion((old) => old || names[0] || "");
    }, (e) => setError(String(e)));
  }, []);

  const done = useCallback((spec: { id: string }) => void onBuilt(spec.id), [onBuilt]);
  const { job, running, start } = useJob<{ id: string }>(done, setError);
  const placed = !!from.area || !!from.spawn;
  const free = projects.filter((p) => !p.instanceId);

  return (
    <details className="card mb-3 max-w-5xl!">
      <summary className="font-semibold">Gioca dal vivo: il mondo nasce mentre cammini</summary>
      <form
        className="mt-3 space-y-3"
        onSubmit={(e) => {
          e.preventDefault();
          setError("");
          void start("live.create", {
            name,
            worldId: project || undefined,
            map: { area: from.area, spawn: from.spawn, settings },
            version,
            viewDistance: distance,
            port,
            lan,
            acceptEula: eula,
          });
        }}
      >
        <p className="text-xs text-dim">
          Arnis avvia un server Vanilla e costruisce il terreno attorno ai giocatori. Parte dal punto scelto sulla mappa e usa le
          opzioni qui sopra, tranne alcune avanzate: se ne hai scelta una, te lo dice. Con questo server il plugin CairnAdmin e gli aiutanti non funzionano.
        </p>
        <div className="flex flex-wrap gap-3">
          <label className="min-w-48 flex-1">
            Nome del server
            <input className="field mt-1 w-full" required value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <label className="min-w-48 flex-1">
            Mondo
            <select className="field mt-1 w-full" value={project} onChange={(e) => setProject(e.target.value)}>
              <option value="">Nuovo, da questo punto</option>
              {free.map((p) => (
                <option key={p.id} value={p.id}>
                  Continua: {p.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            Versione di Minecraft
            <select className="field mt-1 block w-40" value={version} onChange={(e) => setVersion(e.target.value)}>
              {versions.map((v) => (
                <option key={v}>{v}</option>
              ))}
            </select>
          </label>
          <label>
            Distanza visiva
            <input className="field mt-1 block w-28" type="number" min={4} max={32} value={distance} onChange={(e) => setDistance(Number(e.target.value))} />
          </label>
          <label>
            Porta
            <input className="field mt-1 block w-28" type="number" min={1024} max={65535} value={port} onChange={(e) => setPort(Number(e.target.value))} />
          </label>
        </div>
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={lan} onChange={(e) => setLan(e.target.checked)} />
          Fai entrare anche chi è nella stessa rete Wi-Fi
        </label>
        <p>
          <label className="inline-flex items-center gap-2">
            <input type="checkbox" checked={eula} onChange={(e) => setEula(e.target.checked)} />
            Accetto le condizioni di Minecraft (EULA)
          </label>{" "}
          <button type="button" className="text-xs text-ember underline" onClick={() => void invoke("open_link", { url: "https://aka.ms/MinecraftEULA" })}>
            Leggile
          </button>
        </p>
        <button className="primary" disabled={running || !eula || !name.trim() || !version || (!project && !placed)}>
          Crea il server dal vivo
        </button>
        {!project && !placed && <p className="text-xs text-sand">Scegli prima sulla mappa una zona o il punto di partenza.</p>}
        {running && job && (
          <div className="flex items-center gap-3">
            <JobBar job={job} />
          </div>
        )}
        {error && <p className="text-rust">{error}</p>}
      </form>
    </details>
  );
}
