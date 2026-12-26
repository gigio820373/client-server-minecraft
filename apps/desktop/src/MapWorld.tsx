import { invoke } from "@tauri-apps/api/core";
import { useCallback, useState } from "react";
import { JobBar, useJob } from "./useJob";

interface Done {
  exported: string | null;
}

/** "Create from the map": Arnis turns a real place into this server's world. */
export default function MapWorld({ id, stopped }: { id: string; stopped: boolean }) {
  const [point, setPoint] = useState("");
  const [side, setSide] = useState(500);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const done = useCallback((result: Done) => {
    setMessage(
      "Fatto: avvia il server per esplorare la tua zona." +
        (result.exported ? ` Copia per telefono e tablet: ${result.exported}` : ""),
    );
  }, []);
  const failed = useCallback((text: string) => setError(text), []);
  const { job, running, start, cancel } = useJob<Done>(done, failed);
  const link = (url: string) => () => void invoke("open_link", { url });

  return (
    <div className="h-full space-y-3 overflow-y-auto p-6">
      <h3 className="font-semibold">Crea il mondo da un posto vero</h3>
      <p className="text-sm text-dim">
        In Google Maps fai clic destro sul punto, clicca le coordinate per copiarle e incollale qui. Il mondo attuale
        viene messo da parte, non cancellato.
      </p>
      <input
        className="w-full rounded border border-edge bg-slab px-3 py-2"
        placeholder="45.4642, 9.1900"
        value={point}
        onChange={(e) => setPoint(e.target.value)}
      />
      <label className="block text-sm">
        Grandezza{" "}
        <select className="rounded border border-edge bg-slab px-2 py-1" value={side} onChange={(e) => setSide(Number(e.target.value))}>
          <option value={250}>isolato (250 m)</option>
          <option value={500}>quartiere (500 m)</option>
          <option value={1000}>zona (1 km)</option>
          <option value={2000}>grande (2 km, lento)</option>
        </select>
      </label>
      <button
        className="primary"
        disabled={!stopped || running || !point.trim()}
        onClick={() => {
          setError("");
          setMessage("");
          void start("world.fromMap", { instanceId: id, point, side });
        }}
      >
        Crea la mappa
      </button>
      {!stopped && <p className="text-sm text-dim">Prima ferma il server.</p>}
      {running && job && (
        <div className="flex items-center gap-3">
          <JobBar job={job} onCancel={cancel} />
        </div>
      )}
      {message && <p className="text-sm select-text">{message}</p>}
      {error && <p className="text-sm text-rust">{error}</p>}
      <p className="border-t border-edge pt-3 text-xs text-dim">
        Mondo generato con Arnis di Louis Erbkamm (louis-e) e collaboratori (Apache 2.0). Dati ©
        OpenStreetMap contributors. Building data by the Arnis project: solo uso non commerciale.
      </p>
      <div className="flex gap-2">
        <button className="button" onClick={link("https://github.com/louis-e/arnis")}>Progetto Arnis</button>
        <button className="button" onClick={link("https://www.openstreetmap.org/copyright")}>OpenStreetMap</button>
      </div>
    </div>
  );
}
