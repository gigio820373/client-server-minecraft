import { useCallback, useEffect, useState, type ReactNode } from "react";
import { rpc, useTauriEvent } from "./api";
import { lasting, when } from "./format";
import type { Instance } from "./types";
import { JobBar, useJob } from "./useJob";
import { usePolling } from "./usePolling";
import type { World as KeptWorld } from "./Worlds";

interface Status {
  supported: boolean;
  reason: string | null;
  running: boolean;
  installed: boolean;
  upToDate: boolean;
  version: string;
  linked: boolean;
  connected: { minecraft: string; server: string; plugin: string; capabilities: string[] } | null;
  problem: string | null;
  permissions: { id: string; label: string; usual: boolean; granted: boolean }[];
}

interface ServerStatus {
  uptimeSeconds: number;
  tps: number[];
  mspt: number;
  memoryUsedMb: number;
  memoryMaxMb: number;
  players: number;
  maxPlayers: number;
}

interface LoadedWorld {
  name: string;
  time: number;
  weather: string;
  difficulty: string;
  spawn: number[];
  border: { size: number; x: number; z: number };
  minY: number;
  maxY: number;
  loadedChunks: number;
  players: number;
  main: boolean;
}

interface Player {
  id: string;
  name: string;
  world: string;
  position: number[];
  gamemode: string;
  health: number;
  ping: number;
  operator: boolean;
}

interface Access {
  whitelistOn: boolean;
  whitelist: string[];
  operators: string[];
}

interface EditOutcome {
  editId?: string;
  changed?: number;
  same?: number;
  keptContainers?: number;
  missing?: number;
}

interface Edit {
  editId: string;
  at: number;
  world: string;
  /** 0 when a crash cut the count short. */
  blocks: number;
  undo: boolean;
}

type Call = <T>(op: string, args?: object) => Promise<T>;

const MODES = [
  ["survival", "Sopravvivenza"],
  ["creative", "Creativa"],
  ["adventure", "Avventura"],
  ["spectator", "Spettatore"],
];
const WEATHER = [
  ["clear", "Sereno"],
  ["rain", "Pioggia"],
  ["thunder", "Temporale"],
];
const DIFFICULTY = [
  ["peaceful", "Pacifica"],
  ["easy", "Facile"],
  ["normal", "Normale"],
  ["hard", "Difficile"],
];

/** Everything that can be done while friends keep playing. */
export default function Live({ instance }: { instance: Instance }) {
  const id = instance.id;
  const stopped = instance.state === "stopped" || instance.state === "crashed";
  const [status, setStatus] = useState<Status | null>(null);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [section, setSection] = useState<"worlds" | "players" | "blocks" | "log">("worlds");

  const refresh = useCallback(async () => {
    try {
      setStatus(await rpc<Status>("admin.status", { instanceId: id }));
    } catch (e) {
      setError(String(e));
    }
  }, [id]);
  useEffect(() => void refresh(), [refresh, instance.state]);
  // The plugin answers only once the server has finished starting.
  usePolling(refresh, 3000, !!status?.linked && status.running && !status.connected);

  const call: Call = (op, args = {}) => rpc("admin.call", { instanceId: id, op, args });
  const act = async (work: () => Promise<unknown>, text = "") => {
    setBusy(true);
    setError("");
    setMessage("");
    try {
      await work();
      setMessage(text);
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };

  if (!status) return <p className="p-5 text-sm text-dim">{error || "Carico…"}</p>;
  const can = (op: string) => !!status.connected?.capabilities.includes(op);
  const sections: [typeof section, string, boolean][] = [
    ["worlds", "Mondi", can("worlds.list")],
    ["players", "Giocatori", can("players.list")],
    ["blocks", "Blocchi", can("blocks.preview")],
    ["log", "Registro", status.installed],
  ];

  return (
    <div className="page">
      <Setup status={status} stopped={stopped} busy={busy} onAct={(work, text) => act(async () => { await work(); await refresh(); }, text)} id={id} />
      {message && <p className="mb-3 text-moss">{message}</p>}
      {error && <p className="mb-3 text-rust">{error}</p>}
      {status.connected && can("server.status") && <Numbers call={call} />}
      {(status.connected || status.installed) && (
        <div role="tablist" className="mb-3 flex gap-2">
          {sections
            .filter(([, , show]) => show)
            .map(([key, label]) => (
              <button key={key} role="tab" aria-selected={section === key} className={section === key ? "primary" : "button"} onClick={() => setSection(key)}>
                {label}
              </button>
            ))}
        </div>
      )}
      {status.connected && section === "worlds" && can("worlds.list") && <LiveWorlds call={call} can={can} act={act} busy={busy} />}
      {status.connected && section === "players" && can("players.list") && <Players call={call} can={can} act={act} busy={busy} />}
      {status.connected && section === "blocks" && can("blocks.preview") && <Blocks id={id} call={call} can={can} />}
      {section === "log" && status.installed && <Log id={id} />}
    </div>
  );
}

function Setup({
  id,
  status,
  stopped,
  busy,
  onAct,
}: {
  id: string;
  status: Status;
  stopped: boolean;
  busy: boolean;
  onAct: (work: () => Promise<unknown>, text?: string) => void;
}) {
  const [chosen, setChosen] = useState<string[] | null>(null);
  const permissions = chosen ?? status.permissions.filter((p) => (status.linked ? p.granted : p.usual)).map((p) => p.id);
  if (!status.supported) {
    return (
      <p className="card mb-3">
        Per questo server l'amministrazione live non c'è: {status.reason}. Dalle schede Console e Impostazioni puoi comunque fare molto.
      </p>
    );
  }
  const install = (enabled: boolean) => () => rpc("admin.install", { instanceId: id, enabled });
  const state = status.connected
    ? `Collegato a ${status.connected.server} ${status.connected.minecraft}, plugin ${status.connected.plugin}.`
    : !status.installed
      ? "Il plugin CairnAdmin non è installato."
      : !status.linked
        ? "Il plugin è installato ma non collegato."
        : status.running
          ? `In attesa del server. ${status.problem ?? ""}`
          : "Collegamento pronto: avvia il server.";
  return (
    <section className="card mb-3 space-y-2">
      <p className="flex flex-wrap items-center gap-2">
        <span className={`size-2 rounded-full ${status.connected ? "bg-moss" : "border border-dim"}`} />
        <span className="flex-1">{state}</span>
        {!status.installed && (
          <button className="primary" disabled={!stopped || busy} onClick={() => onAct(install(true), "Installato. Ora crea il collegamento.")}>
            Installa il plugin
          </button>
        )}
        {status.installed && !status.upToDate && (
          <button className="primary" disabled={!stopped || busy} onClick={() => onAct(install(true), "Aggiornato.")}>
            Aggiorna alla {status.version}
          </button>
        )}
      </p>
      {busy && stopped && <p className="text-xs text-dim" aria-live="polite">Un momento: prima di cambiare i plugin Cairn fa un backup…</p>}
      {!stopped && (!status.installed || !status.upToDate) && <p className="text-xs text-sand">Serve il server fermo: il plugin si carica all'avvio.</p>}
      {!status.installed && (
        <p className="text-xs text-dim">
          Aggiunge un file nella cartella plugins, dopo un backup. Risponde solo a Cairn, solo da questo computer. Chi gioca non deve
          installare niente.
        </p>
      )}
      {status.installed && (
        <details open={!status.linked}>
          <summary className="text-dim">Collegamento e permessi</summary>
          <div className="mt-2 grid gap-1 md:grid-cols-2">
            {status.permissions.map((p) => (
              <label key={p.id} className="flex items-start gap-2 text-xs">
                <input
                  type="checkbox"
                  className="mt-0.5"
                  checked={permissions.includes(p.id)}
                  onChange={(e) => setChosen(e.target.checked ? [...permissions, p.id] : permissions.filter((x) => x !== p.id))}
                />
                {p.label}
              </label>
            ))}
          </div>
          <div className="mt-3 flex flex-wrap gap-2">
            <button
              className={status.linked ? "button" : "primary"}
              disabled={busy || (status.linked && !chosen)}
              onClick={() => {
                setChosen(null);
                onAct(() => rpc("admin.link", { instanceId: id, permissions }), "Collegamento pronto.");
              }}
            >
              {status.linked ? "Salva i permessi" : "Collega"}
            </button>
            {status.linked && (
              <button className="button text-rust" disabled={busy} onClick={() => onAct(() => rpc("admin.revoke", { instanceId: id }), "Accesso revocato.")}>
                Revoca l'accesso
              </button>
            )}
            <button className="button" disabled={!stopped || busy} onClick={() => onAct(install(false), "Plugin tolto.")}>
              Togli il plugin
            </button>
          </div>
        </details>
      )}
    </section>
  );
}

function Numbers({ call }: { call: Call }) {
  const [now, setNow] = useState<ServerStatus | null>(null);
  usePolling(() => call<ServerStatus>("server.status").then(setNow, () => setNow(null)), 3000);
  if (!now) return null;
  const facts: [string, ReactNode][] = [
    ["TPS", now.tps?.[0]?.toLocaleString("it-IT") ?? "non disponibile"],
    ["Tempo per tick", `${now.mspt?.toLocaleString("it-IT") ?? "?"} ms`],
    ["Memoria", `${now.memoryUsedMb} di ${now.memoryMaxMb} MB`],
    ["Giocatori", `${now.players} di ${now.maxPlayers}`],
    ["Acceso da", lasting(now.uptimeSeconds)],
  ];
  return (
    <dl className="card mb-3 flex flex-wrap gap-x-8 gap-y-2">
      {facts.map(([name, value]) => (
        <div key={name}>
          <dt className="text-xs text-dim">{name}</dt>
          <dd className="font-semibold">{value}</dd>
        </div>
      ))}
    </dl>
  );
}

interface Section {
  call: Call;
  can: (op: string) => boolean;
  act: (work: () => Promise<unknown>, text?: string) => Promise<void>;
  busy: boolean;
}

function LiveWorlds({ call, can, act, busy }: Section) {
  const [worlds, setWorlds] = useState<LoadedWorld[]>([]);
  const [rules, setRules] = useState<{ world: string; all: Record<string, boolean | number> } | null>(null);
  const [filter, setFilter] = useState("");
  const read = () => call<LoadedWorld[]>("worlds.list").then(setWorlds, () => {});
  usePolling(read, 3000);
  const write = can("world.set");
  const set = (world: string, args: object, text: string) => void act(async () => {
    await call("world.set", { world, ...args });
    await read();
  }, text);
  const openRules = (world: string) => void act(async () => setRules({ world, all: await call("world.rules", { world }) }));

  return (
    <ul className="space-y-2">
      {worlds.map((w) => (
        <li key={w.name} className="card space-y-2">
          <p>
            <span className="font-semibold">{w.name}</span>{" "}
            <span className="text-xs text-dim">
              ora {String(Math.floor(((w.time + 6000) % 24000) / 1000)).padStart(2, "0")}:00 · {w.loadedChunks} chunk caricati · {w.players} giocatori ·
              spawn {w.spawn.join(", ")} · bordo {Math.round(w.border.size).toLocaleString("it-IT")}
            </span>
          </p>
          {write && (
            <div className="flex flex-wrap items-center gap-2">
              {[["Alba", 0], ["Mezzogiorno", 6000], ["Notte", 14000]].map(([label, time]) => (
                <button key={label} className="button text-xs" disabled={busy} onClick={() => set(w.name, { time }, "Ora cambiata.")}>
                  {label}
                </button>
              ))}
              <Choice label={`Meteo di ${w.name}`} value={w.weather} all={WEATHER} disabled={busy} onChange={(weather) => set(w.name, { weather }, "Meteo cambiato.")} />
              <Choice label={`Difficoltà di ${w.name}`} value={w.difficulty} all={DIFFICULTY} disabled={busy} onChange={(difficulty) => set(w.name, { difficulty }, "Difficoltà cambiata, fino al riavvio. Per sempre: scheda Impostazioni.")} />
              <button className="button text-xs" disabled={busy} onClick={() => void act(() => call("world.save", { world: w.name }), "Mondo salvato.")}>
                Salva il mondo
              </button>
              <button className="button text-xs" aria-expanded={rules?.world === w.name} onClick={() => (rules?.world === w.name ? setRules(null) : openRules(w.name))}>
                Regole
              </button>
            </div>
          )}
          {write && (
            <details className="text-xs">
              <summary className="text-dim">Spawn e bordo</summary>
              <Numeric names={["x", "y", "z"]} start={w.spawn} button="Sposta lo spawn" disabled={busy} onDone={(spawn) => set(w.name, { spawn }, "Spawn spostato.")} />
              <Numeric names={["larghezza", "centro x", "centro z"]} start={[w.border.size, w.border.x, w.border.z]} button="Cambia il bordo" disabled={busy} onDone={([borderSize, borderX, borderZ]) => set(w.name, { borderSize, borderX, borderZ }, "Bordo cambiato.")} />
            </details>
          )}
          {rules?.world === w.name && (
            <div>
              <input className="field mb-2 w-full py-1!" type="search" placeholder="Cerca una regola" value={filter} onChange={(e) => setFilter(e.target.value)} />
              <ul className="grid max-h-72 gap-x-6 gap-y-1 overflow-y-auto md:grid-cols-2">
                {Object.entries(rules.all).filter(([name]) => name.toLowerCase().includes(filter.toLowerCase())).map(([name, value]) => (
                  <li key={name}>
                    <Rule name={name} value={value} disabled={busy || !can("world.rule")} onChange={(next) => void act(async () => {
                      setRules({ world: w.name, all: await call("world.rule", { world: w.name, rule: name, value: String(next) }) });
                    }, `${name} cambiata.`)} />
                  </li>
                ))}
              </ul>
            </div>
          )}
        </li>
      ))}
    </ul>
  );
}

function Rule({ name, value, disabled, onChange }: { name: string; value: boolean | number; disabled: boolean; onChange: (v: boolean | number) => void }) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  if (typeof value === "boolean") {
    return (
      <label className="flex items-center gap-2 text-xs">
        <input type="checkbox" disabled={disabled} checked={value} onChange={(e) => onChange(e.target.checked)} />
        {name}
      </label>
    );
  }
  return (
    <label className="flex items-center gap-2 text-xs">
      <input className="field w-20 py-0.5!" type="number" disabled={disabled} value={text} onChange={(e) => setText(e.target.value)} onBlur={() => text !== "" && Number(text) !== value && onChange(Number(text))} />
      {name}
    </label>
  );
}

function Choice({ label, value, all, disabled, onChange }: { label: string; value: string; all: string[][]; disabled: boolean; onChange: (v: string) => void }) {
  return (
    <select className="field py-1! text-xs" aria-label={label} disabled={disabled} value={value} onChange={(e) => onChange(e.target.value)}>
      {all.map(([v, name]) => (
        <option key={v} value={v}>
          {name}
        </option>
      ))}
    </select>
  );
}

function Numeric({ names, start, button, disabled, onDone }: { names: string[]; start: number[]; button: string; disabled: boolean; onDone: (values: number[]) => void }) {
  const [values, setValues] = useState(start.map((n) => String(Math.floor(n))));
  return (
    <form
      className="mt-2 flex flex-wrap items-end gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        onDone(values.map(Number));
      }}
    >
      {names.map((name, i) => (
        <label key={name} className="text-dim">
          {name}
          <input className="field block w-28 py-1!" type="number" required value={values[i]} onChange={(e) => setValues(values.map((v, j) => (i === j ? e.target.value : v)))} />
        </label>
      ))}
      <button className="button" disabled={disabled}>
        {button}
      </button>
    </form>
  );
}

function Players({ call, can, act, busy }: Section) {
  const [players, setPlayers] = useState<Player[]>([]);
  const [access, setAccess] = useState<Access | null>(null);
  const [bag, setBag] = useState<{ name: string; items: { slot: number; item: string; amount: number; special: boolean }[] } | null>(null);
  const [name, setName] = useState("");
  const [kicking, setKicking] = useState("");
  const read = () => call<Player[]>("players.list").then(setPlayers, () => {});
  usePolling(read, 3000);
  const readAccess = useCallback(() => call<Access>("access.list").then(setAccess, () => {}), []);
  useEffect(() => void readAccess(), [readAccess]);
  const write = can("player.teleport");
  const allow = (list: string, who: string, on: boolean) => void act(async () => setAccess(await call<Access>("access.set", { list, name: who, on })), "Fatto.");

  return (
    <div className="space-y-3">
      {players.length === 0 && <p className="card text-center text-dim">Non c'è nessuno in questo momento.</p>}
      <ul className="space-y-2">
        {players.map((p) => (
          <li key={p.id} className="card space-y-2">
            <p>
              <span className="font-semibold">{p.name}</span>
              {p.operator && <span className="text-xs text-ember"> operatore</span>}{" "}
              <span className="text-xs text-dim">
                {p.world} · {p.position.map(Math.round).join(", ")} · vita {Math.round(p.health)} · {p.ping} ms
              </span>
            </p>
            {write && (
              <div className="flex flex-wrap items-center gap-2">
                <Choice label={`Modalità di ${p.name}`} value={p.gamemode} all={MODES} disabled={busy} onChange={(mode) => void act(async () => {
                  await call("player.gamemode", { player: p.id, mode });
                  await read();
                }, "Modalità cambiata.")} />
                <select className="field py-1! text-xs" aria-label={`Porta ${p.name} da`} value="" disabled={busy || players.length < 2} onChange={(e) => void act(() => call("player.teleport", { player: p.id, to: e.target.value }), "Spostato.")}>
                  <option value="">Porta da…</option>
                  {players.filter((o) => o.id !== p.id).map((o) => (
                    <option key={o.id} value={o.id}>
                      {o.name}
                    </option>
                  ))}
                </select>
                {can("player.inventory") && (
                  <button className="button text-xs" onClick={() => void act(async () => setBag(await call("player.inventory", { player: p.id })))}>
                    Inventario
                  </button>
                )}
                <button className="button text-xs text-rust" disabled={busy} onBlur={() => setKicking("")} onClick={() => {
                  if (kicking !== p.id) return setKicking(p.id);
                  setKicking("");
                  void act(async () => {
                    await call("player.kick", { player: p.id });
                    await read();
                  }, "Fatto uscire.");
                }}>
                  {kicking === p.id ? "Confermi?" : "Fai uscire"}
                </button>
              </div>
            )}
          </li>
        ))}
      </ul>
      {bag && (
        <section className="card">
          <p className="mb-2 flex">
            <span className="flex-1 font-semibold">Inventario di {bag.name}</span>
            <button className="ghost" onClick={() => setBag(null)}>
              Chiudi
            </button>
          </p>
          <ul className="grid grid-cols-2 gap-1 text-xs md:grid-cols-3">
            {bag.items.map((i) => (
              <li key={i.slot}>
                {i.amount} × {i.item.replace("minecraft:", "")}
                {i.special && <span className="text-dim"> (speciale)</span>}
              </li>
            ))}
          </ul>
        </section>
      )}
      {access && (
        <section className="card space-y-2">
          <h3 className="font-semibold">Whitelist e operatori</h3>
          <p className="text-xs text-dim">La whitelist è {access.whitelistOn ? "attiva" : "spenta: entra chiunque abbia un account"}. Gli operatori possono usare tutti i comandi.</p>
          {can("access.set") && (
            <form className="flex flex-wrap gap-2" onSubmit={(e) => {
              e.preventDefault();
              allow("whitelist", name.trim(), true);
              setName("");
            }}>
              <input className="field flex-1" placeholder="Nome del giocatore" aria-label="Nome del giocatore" value={name} onChange={(e) => setName(e.target.value)} />
              <button className="button" disabled={busy || !name.trim()}>
                Aggiungi alla whitelist
              </button>
              <button type="button" className="button" disabled={busy || !name.trim()} onClick={() => {
                allow("operators", name.trim(), true);
                setName("");
              }}>
                Rendi operatore
              </button>
            </form>
          )}
          {(["whitelist", "operators"] as const).map((list) => (
            <p key={list} className="flex flex-wrap gap-1 text-xs">
              <span className="text-dim">{list === "whitelist" ? "Whitelist:" : "Operatori:"}</span>
              {access[list].length === 0 && "nessuno"}
              {access[list].map((who) => (
                <span key={who} className="rounded bg-raised px-1.5">
                  {who}
                  {can("access.set") && (
                    <button className="ml-1 text-rust" aria-label={`Togli ${who} da ${list === "whitelist" ? "whitelist" : "operatori"}`} disabled={busy} onClick={() => allow(list, who, false)}>
                      ×
                    </button>
                  )}
                </span>
              ))}
            </p>
          ))}
        </section>
      )}
    </div>
  );
}

const say = (n: number | undefined) => (n ?? 0).toLocaleString("it-IT");

function Blocks({ id, call, can }: { id: string; call: Call; can: (op: string) => boolean }) {
  const [worlds, setWorlds] = useState<LoadedWorld[]>([]);
  const [kept, setKept] = useState<KeptWorld[]>([]);
  const [edits, setEdits] = useState<Edit[]>([]);
  const [undoing, setUndoing] = useState("");
  const [world, setWorld] = useState("");
  const [kind, setKind] = useState<"fill" | "replace" | "file" | "world">("fill");
  const [from, setFrom] = useState(["0", "64", "0"]);
  const [to, setTo] = useState(["0", "64", "0"]);
  const [at, setAt] = useState(["0", "64", "0"]);
  const [state, setState] = useState("minecraft:stone");
  const [only, setOnly] = useState("minecraft:dirt");
  const [path, setPath] = useState("");
  const [source, setSource] = useState("");
  const [withAir, setWithAir] = useState(false);
  const [containers, setContainers] = useState(false);
  const [seen, setSeen] = useState("");
  const [preview, setPreview] = useState<EditOutcome | null>(null);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");

  const load = useCallback(() => {
    call<LoadedWorld[]>("worlds.list").then((all) => {
      setWorlds(all);
      setWorld((old) => old || all[0]?.name || "");
    }, (e) => setError(String(e)));
    call<Edit[]>("edits.list").then(setEdits, () => {});
    rpc<KeptWorld[]>("world.list").then((all) => setKept(all.filter((w) => !w.trashedAt && !w.running)), () => {});
  }, [id]);
  useEffect(load, [load]);
  useTauriEvent<{ paths: string[] }>("tauri://drag-drop", ({ paths }) => {
    if (paths[0]) {
      setPath(paths[0]);
      setKind("file");
    }
  });

  const done = useCallback((result: EditOutcome) => {
    if (result.editId) {
      setPreview(null);
      setSeen("");
      setMessage(`Cambiati ${say(result.changed)} blocchi.${result.keptContainers ? ` ${say(result.keptContainers)} contenitori lasciati com'erano.` : ""}${result.same ? ` ${say(result.same)} non toccati, perché erano già così o cambiati da altri.` : ""}`);
      load();
    } else {
      setPreview(result);
    }
  }, [load]);
  const { job, running, start, cancel } = useJob<EditOutcome>(done, useCallback((text: string) => {
    setError(text);
    load();
  }, [load]));

  const point = (text: string[]) => text.map(Number);
  const structure = kind === "file" || kind === "world";
  const args = structure
    ? {
        instanceId: id,
        world,
        at: point(at),
        source: kind === "file" ? { path } : { worldId: source, from: point(from), to: point(to) },
        withAir,
        replaceContainers: containers,
      }
    : { instanceId: id, args: { world, from: point(from), to: point(to), state, only: kind === "replace" ? only : undefined, replaceContainers: containers } };
  const key = JSON.stringify([kind, args]);
  const volume = point(from).reduce((all, n, i) => all * (Math.abs(Number(to[i]) - n) + 1), 1);

  function go(real: boolean) {
    setError("");
    setMessage("");
    setPreview(null);
    if (!real) setSeen(key);
    if (structure) void start("admin.paste", { ...args, preview: !real });
    else void start("admin.run", { ...args, op: real ? "blocks.apply" : "blocks.preview" });
  }

  const kinds: [typeof kind, string][] = [
    ["fill", "Riempi una zona"],
    ["replace", "Sostituisci un blocco"],
    ["file", "Struttura da un file"],
    ["world", "Pezzo di un altro mondo"],
  ];
  return (
    <div className="space-y-3">
      <section className="card space-y-3">
        <div className="flex flex-wrap gap-2">
          <select className="field" aria-label="Cosa fare" value={kind} onChange={(e) => setKind(e.target.value as typeof kind)}>
            {kinds.map(([v, name]) => (
              <option key={v} value={v}>
                {name}
              </option>
            ))}
          </select>
          <select className="field" aria-label="In quale mondo" value={world} onChange={(e) => setWorld(e.target.value)}>
            {worlds.map((w) => (
              <option key={w.name}>{w.name}</option>
            ))}
          </select>
        </div>
        {kind === "file" && (
          <input className="field w-full" placeholder="Trascina qui un file .schem o .nbt" aria-label="File della struttura" value={path} onChange={(e) => setPath(e.target.value)} />
        )}
        {kind === "world" && (
          <select className="field w-full" aria-label="Mondo di partenza" value={source} onChange={(e) => setSource(e.target.value)}>
            <option value="">Quale mondo, anche fatto dalla mappa…</option>
            {kept.map((w) => (
              <option key={w.id} value={w.id}>
                {w.name}
              </option>
            ))}
          </select>
        )}
        {kind !== "file" && (
          <>
            <Corner label={kind === "world" ? "Prendi da" : "Da"} value={from} onChange={setFrom} />
            <Corner label="A" value={to} onChange={setTo} />
            <p className="text-xs text-dim">{say(volume)} blocchi, al massimo 500.000.</p>
          </>
        )}
        {structure && <Corner label="Metti l'angolo più basso a" value={at} onChange={setAt} />}
        {kind === "replace" && (
          <label className="block">
            Blocco da togliere
            <input className="field mt-1 w-full font-mono text-xs" value={only} onChange={(e) => setOnly(e.target.value)} />
          </label>
        )}
        {!structure && (
          <label className="block">
            Blocco da mettere
            <input className="field mt-1 w-full font-mono text-xs" value={state} onChange={(e) => setState(e.target.value)} />
          </label>
        )}
        {structure && (
          <label className="flex items-center gap-2 text-xs">
            <input type="checkbox" checked={withAir} onChange={(e) => setWithAir(e.target.checked)} />
            Anche l'aria della struttura, che svuota quello che c'è
          </label>
        )}
        <label className="flex items-center gap-2 text-xs">
          <input type="checkbox" checked={containers} onChange={(e) => setContainers(e.target.checked)} />
          Sostituisci anche casse e cartelli: quello che contengono si perde e non si può ripristinare
        </label>
        <div className="flex flex-wrap items-center gap-2">
          <button className="button" disabled={running || !world} onClick={() => go(false)}>
            Anteprima
          </button>
          {can("blocks.apply") && (
            <button className="primary" disabled={running || seen !== key || !preview?.changed} title={seen === key ? "" : "Prima guarda l'anteprima"} onClick={() => go(true)}>
              Applica
            </button>
          )}
          {preview && seen === key && (
            <p className="text-sm" aria-live="polite">
              Cambierebbero {say(preview.changed)} blocchi; {say(preview.same)} restano uguali
              {!!preview.keptContainers && `, ${say(preview.keptContainers)} contenitori non si toccano`}
              {!!preview.missing && `, ${say(preview.missing)} sono in terreno che non esiste ancora`}.
            </p>
          )}
        </div>
        {running && job && (
          <div className="flex items-center gap-3">
            <JobBar job={job} onCancel={cancel} />
          </div>
        )}
        {message && <p className="text-moss">{message}</p>}
        {error && <p className="text-rust">{error}</p>}
      </section>
      {edits.length > 0 && (
        <section className="card">
          <h3 className="mb-2 font-semibold">Modifiche che puoi disfare</h3>
          <ul className="space-y-1">
            {edits.map((e) => (
              <li key={e.editId} className="flex items-center gap-2 text-xs">
                <span className="flex-1">
                  {when(e.at)} · {e.world}
                  {e.blocks > 0 && ` · ${say(e.blocks)} blocchi`}
                  {e.undo && " · annullamento di una modifica"}
                </span>
                <button className="button text-xs" disabled={running || !can("blocks.undo")} onBlur={() => setUndoing("")} onClick={() => {
                  if (undoing !== e.editId) return setUndoing(e.editId);
                  setUndoing("");
                  setError("");
                  void start("admin.run", { instanceId: id, op: "blocks.undo", args: { editId: e.editId } });
                }}>
                  {undoing === e.editId ? `Confermi, in ${e.world}?` : "Disfa"}
                </button>
              </li>
            ))}
          </ul>
          <p className="mt-2 text-xs text-dim">Quello che i giocatori hanno cambiato dopo resta com'è.</p>
        </section>
      )}
    </div>
  );
}

function Corner({ label, value, onChange }: { label: string; value: string[]; onChange: (next: string[]) => void }) {
  return (
    <fieldset className="flex flex-wrap items-center gap-2">
      <legend className="float-left w-44">{label}</legend>
      {["x", "y", "z"].map((axis, i) => (
        <input key={axis} className="field w-24 py-1!" type="number" aria-label={`${label}, ${axis}`} value={value[i]} onChange={(e) => onChange(value.map((v, j) => (i === j ? e.target.value : v)))} />
      ))}
    </fieldset>
  );
}

function Log({ id }: { id: string }) {
  const [lines, setLines] = useState<{ at: number; client: string; operation: string; about: string; outcome: string }[]>([]);
  usePolling(() => rpc<typeof lines>("admin.log", { instanceId: id }).then(setLines, () => {}), 3000);
  if (!lines.length) return <p className="card text-center text-dim">Ancora niente.</p>;
  return (
    <ul className="card space-y-1 text-xs select-text">
      {lines.map((l, i) => (
        <li key={`${l.at}-${i}`}>
          <span className="text-dim">{when(l.at)}</span> {l.client || "sconosciuto"}: {l.operation} {l.about}{" "}
          <span className={l.outcome === "ok" ? "text-moss" : "text-rust"}>{l.outcome}</span>
        </li>
      ))}
    </ul>
  );
}
