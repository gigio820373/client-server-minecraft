import { useCallback, useEffect, useState } from "react";
import { rpc } from "./api";
import type { Measure, Setting, Tuner as Data } from "./types";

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
    <li className="card mb-2 flex flex-wrap items-center gap-2 py-3">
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

const MODES: [Data["preset"] | "custom", string, string][] = [
  ["smart", "Automatica", "Bilanciata, e risparmia energia quando il portatile va a batteria."],
  ["balanced", "Bilanciata", "Per giocare sullo stesso computer."],
  ["max", "Prestazioni", "Per un computer dedicato al server."],
  ["eco", "Risparmio energetico", "Meno memoria e distanze corte: più silenzioso."],
  ["custom", "Personalizzata", "Decidi tu ogni valore qui sotto."],
];

const WHY: Record<string, string> = {
  memory: "In base alla RAM del computer, a quella libera adesso e al numero di mod.",
  "view-distance": "In base ai core veloci. Cambia solo quanto lontano si vede.",
  "simulation-distance": "Attenzione: cambia il gioco. Farm e redstone lontane dai giocatori si fermano prima.",
};

const gb = (mb: number) => `${(mb / 1024).toFixed(1)} GB`;
const number = (value: number | null, unit = "") => (value === null ? "non rilevato" : `${value.toFixed(1)}${unit}`);

function Result({ m }: { m: Measure }) {
  return (
    <li className="card mb-2 py-3 text-sm">
      <p>
        {m.scenario} · {new Date(m.at * 1000).toLocaleString("it-IT")} · {m.seconds} s · {m.players} giocatori
      </p>
      {m.samples === 0 ? (
        <p className="text-dim">Il server non ha risposto: nessun dato sui tick.</p>
      ) : (
        <p>
          TPS {number(m.tps)} · tick medio {number(m.tickAverage, " ms")} · P95 {number(m.tickP95, " ms")} · peggiore{" "}
          {number(m.tickWorst, " ms")}
        </p>
      )}
      <p className="text-dim">
        CPU {number(m.cpuPercent, "%")} · RAM massima {m.memoryPeakMb === null ? "non rilevata" : gb(m.memoryPeakMb)} · pause
        di Java {m.gcPauses === null ? "non rilevate" : `${m.gcPauses} (${(m.gcTotalMs ?? 0).toFixed(0)} ms)`}
      </p>
    </li>
  );
}

interface Live {
  samples: unknown[];
  tick: { p50: number; p95: number } | null;
  governor: { view: number; simulation: number } | null;
}

export default function Tuner({ id }: { id: string }) {
  const [data, setData] = useState<Data | null>(null);
  const [live, setLive] = useState<Live | null>(null);
  const [error, setError] = useState("");
  const [custom, setCustom] = useState(false);
  const [proposal, setProposal] = useState(false);
  const [notice, setNotice] = useState("");
  const [scenario, setScenario] = useState("Server vuoto");
  const [seconds, setSeconds] = useState(60);
  const [busy, setBusy] = useState(false);

  const load = useCallback(
    () => rpc<Data>("tuner.get", { instanceId: id }).then(setData, (e) => setError(String(e))),
    [id],
  );
  useEffect(() => void load(), [load]);

  const measuring = data?.measuring != null;
  useEffect(() => {
    const read = () => void rpc<Live>("instance.metrics", { instanceId: id }).then(setLive, () => setLive(null));
    read();
    const timer = setInterval(() => {
      read();
      if (measuring) void load();
    }, 2000);
    return () => clearInterval(timer);
  }, [id, load, measuring]);

  async function call(method: string, params: object = {}, done = "") {
    setError("");
    setNotice("");
    setBusy(true);
    try {
      await rpc(method, { instanceId: id, ...params });
      setNotice(done);
    } catch (e) {
      setError(String(e));
    }
    await load();
    setBusy(false);
  }
  const set = (change: object) => call("tuner.set", change);

  if (!data) return <p className="flex-1 px-5 py-4 text-sm text-rust">{error || "Analizzo il computer…"}</p>;
  const hw = data.hardware;
  const pc = data.machine;
  const auto = data.mode === "auto";
  const running = (live?.samples.length ?? 0) > 0;
  const mode = custom ? "custom" : data.preset;
  const locked = data.values.filter((v) => v.setting.type !== "auto").length;
  const changes = data.values.filter((v) => v.current !== v.planned);

  return (
    <div className="page">
      <section className="card mb-3 text-sm">
        <p>
          {pc.system ?? "Sistema non rilevato"} · {pc.physicalCores ?? "?"} core fisici, {pc.threads} thread
          {hw.coresKnown && hw.efficiencyCores > 0 && ` (${hw.performanceCores} veloci, ${hw.efficiencyCores} a basso consumo)`}
        </p>
        <p>
          RAM {gb(hw.totalMemoryMb)}, libera adesso {pc.availableMemoryMb === null ? "non rilevata" : gb(pc.availableMemoryMb)} ·
          CPU in uso {number(pc.cpuPercent, "%")}
        </p>
        <p className="text-dim">
          Disco {pc.disk ?? "di tipo non rilevato"}, liberi {pc.freeDiskMb === null ? "?" : gb(pc.freeDiskMb)} · Java{" "}
          {data.java ?? "non rilevata"} · {pc.onBattery === true ? "a batteria" : pc.onBattery === false ? "a corrente" : "alimentazione non rilevata"} ·
          temperatura non rilevata
        </p>
        <p>
          {running
            ? live?.tick
              ? `Adesso: tick P50 ${live.tick.p50.toFixed(1)} ms, P95 ${live.tick.p95.toFixed(1)} ms (sotto 50 ms tiene i 20 TPS)`
              : "Server acceso: TPS e tick si leggono in automatico o durante un benchmark (Minecraft 1.20.3 o più)."
            : "Server spento."}
          {live?.governor && ` · distanze ora ${live.governor.view}/${live.governor.simulation}`}
        </p>
        <button className="button mt-2" disabled={busy} onClick={() => void load()}>
          Analizza dispositivo
        </button>
      </section>

      <label className="mb-1 flex items-center gap-2">
        Modalità
        <select
          className="field"
          value={mode}
          onChange={(e) => {
            const next = e.target.value;
            setCustom(next === "custom");
            if (next !== "custom") void set({ preset: next });
          }}
        >
          {MODES.map(([value, name]) => (
            <option key={value} value={value}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <p className="mb-3 text-xs text-dim">{MODES.find(([value]) => value === mode)?.[2]}</p>
      {!custom && locked > 0 && (
        <p className="mb-3 text-sm text-sand">
          {locked === 1 ? "Un valore è bloccato" : `${locked} valori sono bloccati`} a mano e la modalità non li tocca.{" "}
          <button className="underline" onClick={() => setCustom(true)}>
            Mostra
          </button>
        </p>
      )}
      {custom && (
        <ul className="mb-3">
          {data.values.map((v) => (
            <Row key={`${v.key} ${JSON.stringify(v.setting)}`} value={v} onSave={(setting) => void set({ key: v.key, setting })} />
          ))}
        </ul>
      )}

      <label className="mb-3 flex items-start gap-2">
        <input type="checkbox" checked={!data.allowGameplay} onChange={(e) => void set({ allowGameplay: !e.target.checked })} />
        <span>
          Preserva vanilla
          <span className="block text-xs text-dim">Non tocca la distanza di simulazione, così farm e redstone restano come sono.</span>
        </span>
      </label>
      <label className="mb-3 flex items-center gap-2">
        <input type="checkbox" checked={auto} onChange={(e) => void set({ mode: e.target.checked ? "auto" : "manual" })} />
        Applica da solo a ogni avvio
      </label>
      <label className="mb-1 flex items-center gap-2">
        <input type="checkbox" disabled={!auto} checked={data.governor} onChange={(e) => void set({ governor: e.target.checked })} />
        Controllo mentre il server è acceso
      </label>
      <p className="mb-2 text-xs text-dim">
        {data.governorAvailable
          ? "Abbassa le distanze se i tick rallentano e le rialza quando torna tranquillo (usa il plugin CairnBridge)."
          : "Su questo server non cambia le distanze (serve Paper o Purpur 1.20.3+): rinvia solo i backup se è in affanno."}
      </p>
      {data.governor && (
        <form
          key={`${data.slowMs} ${data.calmMs}`}
          className="mb-3 flex flex-wrap items-center gap-2 text-sm"
          onSubmit={(e) => {
            e.preventDefault();
            const form = new FormData(e.currentTarget);
            void set({ slowMs: Number(form.get("slow")), calmMs: Number(form.get("calm")) });
          }}
        >
          Interviene sopra <input className="field w-20" name="slow" type="number" min={25} max={60} defaultValue={data.slowMs} /> ms,
          recupera sotto <input className="field w-20" name="calm" type="number" min={10} max={45} defaultValue={data.calmMs} /> ms
          <button className="button">Salva soglie</button>
        </form>
      )}

      <div className="my-3 flex flex-wrap gap-2">
        <button className="button primary" disabled={busy} onClick={() => void load().then(() => setProposal(true))}>
          Ottimizza
        </button>
        <button
          className="button"
          disabled={busy || running || !data.canRestore}
          onClick={() => void call("tuner.restore", {}, "Ho rimesso la configurazione di prima e spento l'applicazione automatica.")}
        >
          Ripristina configurazione precedente
        </button>
      </div>
      {proposal && (
        <section className="card mb-3">
          {changes.length === 0 ? (
            <p>Il server è già come lo consiglierei.</p>
          ) : (
            <ul>
              {changes.map((v) => (
                <li key={v.key} className="mb-2">
                  {NAMES[v.key] ?? v.key}: {v.current ?? "non scritto"} → <b>{v.planned}</b>
                  <span className={`block text-xs ${v.key === "simulation-distance" ? "text-sand" : "text-dim"}`}>{WHY[v.key]}</span>
                </li>
              ))}
            </ul>
          )}
          {data.reasons.map((r) => (
            <p key={r} className="text-xs text-dim">
              {r}
            </p>
          ))}
          <p className="my-2 text-xs text-dim">
            Valgono al prossimo avvio. Salvo prima una copia, e le opzioni di memoria di Java vengono impostate insieme.
          </p>
          <button
            className="button primary"
            disabled={busy || running}
            onClick={() => void call("tuner.apply", {}, "Fatto. Le modifiche partono al prossimo avvio.").then(() => setProposal(false))}
          >
            Applica modifiche
          </button>
          {running && <span className="ml-2 text-xs text-sand">Prima spegni il server.</span>}
        </section>
      )}
      {notice && <p className="mb-3 text-moss">{notice}</p>}
      {error && <p className="mb-3 text-rust">{error}</p>}

      <h3 className="mt-4 mb-1">Benchmark</h3>
      <p className="mb-2 text-xs text-dim">
        Misura il server com'è adesso, senza creare carico: entra e fai quello che vuoi provare. Ripeti dopo le modifiche per
        confrontare.
      </p>
      <div className="mb-2 flex flex-wrap items-center gap-2">
        <select className="field" value={scenario} onChange={(e) => setScenario(e.target.value)}>
          {data.scenarios.map((name) => (
            <option key={name}>{name}</option>
          ))}
        </select>
        <select className="field" value={seconds} onChange={(e) => setSeconds(Number(e.target.value))}>
          <option value={60}>1 minuto</option>
          <option value={300}>5 minuti</option>
        </select>
        <button
          className="button"
          disabled={busy || !running || measuring}
          onClick={() => void call("tuner.bench", { scenario, seconds })}
        >
          {measuring ? `Misuro… ${data.measuring} s` : "Esegui benchmark"}
        </button>
        {!running && <span className="text-xs text-dim">Avvia il server per misurare.</span>}
      </div>
      <ul>
        {data.measures.slice(0, 4).map((m) => (
          <Result key={m.at} m={m} />
        ))}
      </ul>
    </div>
  );
}
