import { useCallback, useEffect, useState } from "react";
import { rpc } from "./api";
import type { Setting, Tuner as Data } from "./types";

const NAMES: Record<string, string> = {
  memory: "Memoria (MB)",
  "view-distance": "Distanza visiva",
  "simulation-distance": "Distanza di simulazione",
};

function Row({ value, onSave }: { value: Data["values"][number]; onSave: (s: Setting) => void }) {
  const { setting } = value;
  const [type, setType] = useState(setting.type);
  const [first, setFirst] = useState(String(setting.type === "pinned" ? setting.value : setting.type === "range" ? setting.min : value.planned));
  const [last, setLast] = useState(String(setting.type === "range" ? setting.max : value.planned));

  function choose(next: Setting["type"]) {
    setType(next);
    if (next === "auto") onSave({ type: "auto" });
  }

  return (
    <li className="flex flex-wrap items-center gap-2 border-b border-edge py-2">
      <span className="min-w-40 flex-1">
        {NAMES[value.key] ?? value.key}
        <span className="block text-xs text-dim">
          ora {value.current ?? "non scritto"} · al prossimo avvio {value.planned}
        </span>
      </span>
      <select className="field" value={type} onChange={(e) => choose(e.target.value as Setting["type"])}>
        <option value="auto">Automatico</option>
        <option value="pinned">Bloccato</option>
        <option value="range">Intervallo</option>
      </select>
      {type !== "auto" && (
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            onSave(
              type === "pinned"
                ? { type, value: Number(first) }
                : { type: "range", min: Number(first), max: Number(last) },
            );
          }}
        >
          <input className="field w-24" type="number" value={first} onChange={(e) => setFirst(e.target.value)} />
          {type === "range" && (
            <input className="field w-24" type="number" value={last} onChange={(e) => setLast(e.target.value)} />
          )}
          <button className="button">Salva</button>
        </form>
      )}
    </li>
  );
}

export default function Tuner({ id }: { id: string }) {
  const [data, setData] = useState<Data | null>(null);
  const [error, setError] = useState("");

  const load = useCallback(
    () => rpc<Data>("tuner.get", { instanceId: id }).then(setData, (e) => setError(String(e))),
    [id],
  );
  useEffect(() => void load(), [load]);

  async function set(change: object) {
    setError("");
    try {
      await rpc("tuner.set", { instanceId: id, ...change });
    } catch (e) {
      setError(String(e));
    }
    await load();
  }

  if (!data) return <p className="flex-1 px-5 py-4 text-sm text-rust">{error}</p>;
  const hw = data.hardware;
  const auto = data.mode === "auto";

  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4 text-sm">
      <p className="mb-3 text-dim">
        {hw.performanceCores} core veloci{hw.efficiencyCores > 0 && ` e ${hw.efficiencyCores} a basso consumo`} ·{" "}
        {(hw.totalMemoryMb / 1024).toFixed(0)} GB di RAM
      </p>
      <label className="mb-3 flex items-center gap-2">
        <input type="checkbox" checked={auto} onChange={(e) => void set({ mode: e.target.checked ? "auto" : "manual" })} />
        Regola automaticamente a ogni avvio
      </label>
      {data.governorAvailable && (
        <label className="mb-3 flex items-center gap-2">
          <input
            type="checkbox"
            disabled={!auto}
            checked={data.governor}
            onChange={(e) => void set({ governor: e.target.checked })}
          />
          Correggi le distanze anche a server acceso (aggiunge il plugin CairnBridge)
        </label>
      )}
      <label className="mb-3 flex items-center gap-2 text-dim">
        Profilo
        <select className="field" value={data.preset} onChange={(e) => void set({ preset: e.target.value })}>
          <option value="eco">Eco / silenzioso</option>
          <option value="balanced">Bilanciato (gioco sullo stesso PC)</option>
          <option value="max">Massime prestazioni (PC dedicato)</option>
        </select>
      </label>
      {!auto && <p className="mb-3 text-sand">Modalità manuale: questi sono solo suggerimenti, Cairn non scrive nulla.</p>}
      {error && <p className="mb-3 text-rust">{error}</p>}
      <ul>
        {data.values.map((v) => (
          <Row key={`${v.key} ${JSON.stringify(v.setting)}`} value={v} onSave={(setting) => void set({ key: v.key, setting })} />
        ))}
      </ul>
      <ul className="mt-3 text-xs text-dim">
        {data.reasons.map((r) => (
          <li key={r}>{r}</li>
        ))}
      </ul>
      <p className="mt-2 text-xs text-dim">Le modifiche valgono dal prossimo avvio.</p>
    </div>
  );
}
