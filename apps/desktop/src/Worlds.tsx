import { useCallback, useEffect, useState } from "react";
import { rpc, useTauriEvent } from "./api";
import { size, when } from "./format";
import Icon from "./Icon";
import type { Area } from "./MapPicker";
import type { Backups, Instance } from "./types";
import { JobBar, useJob } from "./useJob";

export interface World {
  id: string;
  name: string;
  origin: "new" | "import" | "copy" | "backup" | "arnis" | "server";
  createdAt: number;
  trashedAt: number | null;
  instanceId: string | null;
  instanceName: string | null;
  running: boolean;
  /** The one its server is using. */
  current: boolean;
  sizeBytes: number | null;
  icon: string | null;
  hasMap: boolean;
  /** Only One World projects have them. */
  areas: { id: number; area: Area; createdAt: number }[] | null;
  problem: string | null;
  info: {
    version: string | null;
    seed: string | null;
    spawn: [number, number, number] | null;
    lastPlayed: number | null;
    hardcore: boolean;
  } | null;
}

const ORIGINS: Record<World["origin"], string> = {
  new: "Nuovo",
  import: "Importato",
  copy: "Copia",
  backup: "Da un backup",
  arnis: "Dalla mappa",
  server: "Del server",
};

interface Done {
  path?: string;
  damaged?: string[];
}

/** Every world, in use or kept aside. */
export default function Worlds({ instances }: { instances: Instance[] }) {
  const [worlds, setWorlds] = useState<World[] | null>(null);
  const [source, setSource] = useState("");
  const [search, setSearch] = useState("");
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const [trash, setTrash] = useState(false);
  /** What to do again if the user accepts an unknown version. */
  const [doubt, setDoubt] = useState<object | null>(null);

  const refresh = useCallback(async () => {
    try {
      setWorlds(await rpc<World[]>("world.list"));
    } catch (e) {
      setError(String(e));
    }
  }, []);
  useEffect(() => void refresh(), [refresh, instances]);

  const done = useCallback(
    (result: Done | null) => {
      setMessage(
        result?.path
          ? `Archivio pronto: ${result.path}`
          : result?.damaged?.length
            ? `Fatto, ma ${result.damaged.length} file di terreno sono rovinati: ${result.damaged.slice(0, 5).join(", ")}`
            : result?.damaged
              ? "Fatto. Controllato: è integro."
              : "Fatto.",
      );
      void refresh();
    },
    [refresh],
  );
  const failed = useCallback((text: string) => {
    if (!text.startsWith("Versione da confermare")) setDoubt(null);
    setError(text);
  }, []);
  const { job, running, start, cancel } = useJob<Done | null>(done, failed);

  function run(method: string, params: object) {
    setError("");
    setMessage("");
    setDoubt(method === "world.attach" ? { ...params, unknownVersion: true } : null);
    void start(method, params);
  }

  async function call(method: string, params: object, text = "") {
    setError("");
    setMessage("");
    try {
      await rpc(method, params);
      setMessage(text);
    } catch (e) {
      setError(String(e));
    }
    await refresh();
  }

  useTauriEvent<{ paths: string[] }>("tauri://drag-drop", ({ paths }) => {
    if (paths[0]) setSource(paths[0]);
  });

  const wanted = search.trim().toLowerCase();
  const shown = (worlds ?? []).filter(
    (w) => !!w.trashedAt === trash && (!wanted || `${w.name} ${w.instanceName ?? ""}`.toLowerCase().includes(wanted)),
  );
  const trashed = (worlds ?? []).filter((w) => w.trashedAt).length;

  return (
    <div className="page">
      <h2 className="mb-3 text-xl font-semibold">I miei mondi</h2>
      <form
        className="card mb-3 space-y-2"
        onSubmit={(e) => {
          e.preventDefault();
          run("world.import", { source });
          setSource("");
        }}
      >
        <label className="block">
          Importa un mondo
          <span className="mt-1 flex gap-2">
            <input
              className="field min-w-0 flex-1"
              placeholder="Trascina qui una cartella o un .zip, oppure scrivi il percorso"
              value={source}
              onChange={(e) => setSource(e.target.value)}
            />
            <button className="primary" disabled={!source.trim() || running}>
              Importa
            </button>
          </span>
        </label>
        <p className="text-xs text-dim">L'originale non viene toccato: Cairn ne fa una copia e la controlla.</p>
      </form>

      <FromBackup instances={instances} disabled={running} onRun={run} />

      {running && job && (
        <div className="mb-3 flex items-center gap-3">
          <JobBar job={job} onCancel={cancel} />
        </div>
      )}
      {message && <p className="mb-3 break-words text-moss select-text">{message}</p>}
      {error && <p className="mb-3 break-words text-rust select-text">{error}</p>}
      {doubt && error.startsWith("Versione da confermare") && (
        <button className="button mb-3" onClick={() => run("world.attach", doubt)}>
          Usalo lo stesso (prima Cairn fa un backup)
        </button>
      )}

      <div className="mb-3 flex flex-wrap items-center gap-2">
        <input className="field flex-1" type="search" placeholder="Cerca fra i mondi" aria-label="Cerca fra i mondi" value={search} onChange={(e) => setSearch(e.target.value)} />
        <button className="button" aria-pressed={trash} onClick={() => setTrash(!trash)}>
          {trash ? "Torna ai mondi" : `Cestino (${trashed})`}
        </button>
      </div>

      {!worlds && !error && <p className="text-dim">Carico…</p>}
      {worlds && shown.length === 0 && (
        <p className="card text-center text-dim">{trash ? "Il cestino è vuoto." : "Nessun mondo: avvia un server, importane uno o creane uno dalla mappa."}</p>
      )}
      <ul className="space-y-2">
        {shown.map((world) => (
          <WorldCard key={world.id} world={world} instances={instances} busy={running} onRun={run} onCall={call} />
        ))}
      </ul>
    </div>
  );
}

function FromBackup({
  instances,
  disabled,
  onRun,
}: {
  instances: Instance[];
  disabled: boolean;
  onRun: (method: string, params: object) => void;
}) {
  const [server, setServer] = useState("");
  const [backups, setBackups] = useState<Backups["backups"]>([]);
  const [backup, setBackup] = useState("");
  const [name, setName] = useState("");
  useEffect(() => {
    setBackup("");
    setBackups([]);
    if (server) rpc<Backups>("backup.list", { instanceId: server }).then((all) => setBackups(all.backups), () => {});
  }, [server]);

  return (
    <details className="card mb-3 py-3">
      <summary>Prendi un mondo da un backup</summary>
      <div className="mt-3 flex flex-wrap gap-2">
        <select className="field" aria-label="Server del backup" value={server} onChange={(e) => setServer(e.target.value)}>
          <option value="">Quale server…</option>
          {instances.filter((i) => i.server).map((i) => (
            <option key={i.id} value={i.id}>
              {i.name}
            </option>
          ))}
        </select>
        <select className="field" aria-label="Backup" value={backup} disabled={!backups.length} onChange={(e) => setBackup(e.target.value)}>
          <option value="">{server && !backups.length ? "Nessun backup" : "Quale backup…"}</option>
          {backups.map((b) => (
            <option key={b.id} value={b.id}>
              {when(b.createdAt)} {b.note}
            </option>
          ))}
        </select>
        <input className="field flex-1" placeholder="Nome del nuovo mondo" value={name} onChange={(e) => setName(e.target.value)} />
        <button className="button" disabled={disabled || !backup || !name.trim()} onClick={() => onRun("world.fromBackup", { instanceId: server, backupId: backup, name })}>
          Crea il mondo
        </button>
        <button className="button" disabled={disabled || !backup} onClick={() => onRun("backup.verify", { instanceId: server, backupId: backup })}>
          Controlla il backup
        </button>
      </div>
      <p className="mt-2 text-xs text-dim">Diventa un mondo nuovo: il server resta com'è.</p>
    </details>
  );
}

function WorldCard({
  world,
  instances,
  busy,
  onRun,
  onCall,
}: {
  world: World;
  instances: Instance[];
  busy: boolean;
  onRun: (method: string, params: object) => void;
  onCall: (method: string, params: object, text?: string) => Promise<void>;
}) {
  const [name, setName] = useState(world.name);
  const [server, setServer] = useState("");
  const [picture, setPicture] = useState("");
  const [confirm, setConfirm] = useState("");
  const [seed, setSeed] = useState("");
  const { info } = world;
  const id = { worldId: world.id };
  const locked = busy || world.running;
  const facts = [
    info?.version && `Minecraft ${info.version}`,
    world.sizeBytes !== null && size(world.sizeBytes),
    ORIGINS[world.origin],
    `dal ${new Date(world.createdAt * 1000).toLocaleDateString("it-IT")}`,
    info?.lastPlayed && `ultima volta ${new Date(info.lastPlayed).toLocaleDateString("it-IT")}`,
    info?.hardcore && "hardcore",
    world.areas && `One World, ${world.areas.length} zone`,
  ].filter(Boolean);

  function showMap(area?: number) {
    rpc<{ image: string }>("world.map", { ...id, area }).then((r) => setPicture(r.image), () => setPicture(""));
  }

  return (
    <li className="card">
      <div className="flex items-start gap-3">
        {world.icon ? (
          <img src={world.icon} alt="" className="size-12 rounded-lg" />
        ) : (
          <span className="grid size-12 shrink-0 place-items-center rounded-lg bg-raised text-dim">
            <Icon name="map" size={22} />
          </span>
        )}
        <div className="min-w-0 flex-1">
          <p className="truncate font-semibold">{world.name}</p>
          <p className="text-xs text-dim">{facts.join(" · ")}</p>
          <p className={`text-xs ${world.running ? "text-moss" : "text-dim"}`}>
            {world.instanceName
              ? `${world.current ? "In uso in" : "Nella cartella di"} ${world.instanceName}${world.running ? ", acceso" : ""}`
              : world.trashedAt
                ? `Nel cestino dal ${when(world.trashedAt)}`
                : "Messo da parte"}
          </p>
          {world.problem && <p className="text-xs text-rust">{world.problem}</p>}
        </div>
        {world.trashedAt ? (
          <button className="button" disabled={busy} onClick={() => void onCall("world.untrash", id, "Ripristinato.")}>
            Ripristina
          </button>
        ) : world.instanceId ? (
          <button className="button" disabled={locked} title={world.running ? "Ferma prima il server" : ""} onClick={() => onRun("world.detach", id)}>
            Togli dal server
          </button>
        ) : (
          <span className="flex gap-2">
            <select className="field py-1!" aria-label={`Server per ${world.name}`} value={server} onChange={(e) => setServer(e.target.value)}>
              <option value="">Usa in…</option>
              {instances.filter((i) => i.server).map((i) => (
                <option key={i.id} value={i.id} disabled={i.state !== "stopped" && i.state !== "crashed"}>
                  {i.name}
                  {i.state === "running" ? " (acceso)" : ""}
                </option>
              ))}
            </select>
            <button className="primary" disabled={!server || busy} onClick={() => onRun("world.attach", { ...id, instanceId: server })}>
              Usa
            </button>
          </span>
        )}
      </div>

      <details className="mt-3 text-sm">
        <summary className="text-dim">Altro</summary>
        <div className="mt-3 space-y-3">
          {info && (
            <p className="text-xs text-dim select-text">
              {info.seed !== null && `Seed ${info.seed}. `}
              {info.spawn && `Spawn ${info.spawn.join(", ")}.`}
            </p>
          )}
          {world.trashedAt ? (
            <form
              className="flex flex-wrap gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                void onCall("world.purge", { ...id, name: confirm }, "Eliminato per sempre.");
              }}
            >
              <input className="field flex-1" placeholder={`Scrivi "${world.name}" per confermare`} aria-label="Nome per confermare" value={confirm} onChange={(e) => setConfirm(e.target.value)} />
              <button className="button text-rust" disabled={busy || confirm.trim() !== world.name}>
                Elimina per sempre
              </button>
            </form>
          ) : (
            <>
              <div className="flex flex-wrap gap-2">
                <input className="field flex-1" aria-label="Nome del mondo" value={name} onChange={(e) => setName(e.target.value)} />
                <button className="button" disabled={!name.trim() || name === world.name} onClick={() => void onCall("world.rename", { ...id, name })}>
                  Rinomina
                </button>
                <button className="button" disabled={locked} onClick={() => onRun("world.duplicate", { ...id, name: name === world.name ? `${name} (copia)` : name })}>
                  Duplica
                </button>
              </div>
              <div className="flex flex-wrap gap-2">
                <button className="button" disabled={locked} onClick={() => onRun("world.export", id)}>
                  Esporta nei Download
                </button>
                <button className="button" disabled={locked} onClick={() => onRun("world.check", id)}>
                  Controlla
                </button>
                <button className="button" onClick={() => void onCall("world.open", id)}>
                  Apri la cartella
                </button>
                {world.hasMap && (
                  <button className="button" onClick={() => showMap()}>
                    Mostra la mappa
                  </button>
                )}
                {world.areas?.map((a) => (
                  <button key={a.id} className="button" onClick={() => showMap(a.id)}>
                    Zona {a.id}
                  </button>
                ))}
                {!world.instanceId && (
                  <button className="button text-rust" disabled={busy} onClick={() => void onCall("world.trash", id, "Spostato nel cestino.")}>
                    Sposta nel cestino
                  </button>
                )}
              </div>
              {world.current && world.instanceId && instances.some((i) => i.id === world.instanceId && i.server) && (
                <form
                  className="flex flex-wrap gap-2"
                  onSubmit={(e) => {
                    e.preventDefault();
                    onRun("world.fresh", { instanceId: world.instanceId, seed });
                  }}
                >
                  <input className="field flex-1" placeholder="Seed (vuoto: a caso)" aria-label="Seed del nuovo mondo" value={seed} onChange={(e) => setSeed(e.target.value)} />
                  <button className="button" disabled={locked}>
                    Ricomincia con un mondo nuovo
                  </button>
                </form>
              )}
            </>
          )}
          {picture && <img src={picture} alt={`Mappa di ${world.name}`} className="max-h-96 rounded-lg" />}
        </div>
      </details>
    </li>
  );
}
