import { useCallback, useEffect, useRef, useState } from "react";
import { rpc, useDaemonEvent } from "./api";
import Backups from "./Backups";
import MapWorld from "./MapWorld";
import Bots from "./Bots";
import Console from "./Console";
import Icon, { type IconName } from "./Icon";
import Diagnosis, { type Fix } from "./Diagnosis";
import ExternalChanges from "./Drift";
import Files from "./Files";
import Friends from "./Friends";
import MetricsBar from "./MetricsBar";
import Mods from "./Mods";
import Tuner from "./Tuner";
import type { Instance, InstanceState, Logs } from "./types";

export const STATES: Record<InstanceState, { label: string; dot: string }> = {
  stopped: { label: "Fermo", dot: "bg-edge" },
  running: { label: "Acceso", dot: "bg-moss" },
  stopping: { label: "In arresto", dot: "bg-sand" },
  crashed: { label: "Crash", dot: "bg-rust" },
};

const KEPT_LINES = 2000;

/** One plain sentence on what each screen is for. */
const ABOUT = {
  console: "Qui vedi cosa scrive il server. Quando compare \"Done\" è pronto. In basso puoi mandargli un comando.",
  friends: "Per far entrare i tuoi amici: prima ammetti i loro nomi, poi scegli come si collegano.",
  mods: "Aggiunte che cambiano il gioco. Ferma il server prima di aggiungerle o toglierle.",
  files: "I file di configurazione del server. Cairn ne salva una copia prima di ogni modifica.",
  backups: "Copie del mondo. Se qualcosa va storto puoi tornare a una di queste.",
  tuner: "Cairn regola le impostazioni per far andare il server più fluido sul tuo computer.",
  bots: "L'aiutante che lavora con voi in gioco, e i giocatori finti per provare quanto regge il server.",
  map: "Trasforma un posto vero (una città, un quartiere) nel mondo del server.",
};

/** Follows the log file by offset; events only say when to look again. */
function useConsole(id: string) {
  const [lines, setLines] = useState<string[]>([]);
  const offset = useRef(0);
  const reading = useRef(false);
  const again = useRef(false);

  const read = useCallback(async () => {
    if (reading.current) {
      again.current = true;
      return;
    }
    reading.current = true;
    try {
      for (;;) {
        again.current = false;
        const from = offset.current;
        const logs = await rpc<Logs>("instance.logs", { instanceId: id, fromOffset: from });
        // A reset happened while we were waiting: this answer is stale.
        if (offset.current !== from) continue;
        offset.current = logs.nextOffset;
        if (logs.lines.length) setLines((old) => [...old, ...logs.lines].slice(-KEPT_LINES));
        else if (!again.current) break;
      }
    } catch {
      // The connection banner already reports an unreachable daemon.
    } finally {
      reading.current = false;
    }
  }, [id]);

  const reset = useCallback(() => {
    offset.current = 0;
    setLines([]);
  }, []);

  useEffect(() => void read(), [read]);
  useDaemonEvent((event) => {
    if (event.data.instanceId === id || event.topic === "gap") void read();
  });

  return { lines, read, reset };
}

type Panel = keyof typeof ABOUT;

export default function Server({ instance, onChanged }: { instance: Instance; onChanged: () => Promise<void> }) {
  const { lines, read, reset } = useConsole(instance.id);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [copied, setCopied] = useState(false);
  const [panel, setPanel] = useState<Panel>("console");
  const active = instance.state === "running" || instance.state === "stopping";

  async function act(method: string, extra: object = {}) {
    setBusy(true);
    setError("");
    try {
      // Starting truncates the log.
      if (method === "instance.start") reset();
      await rpc(method, { instanceId: instance.id, ...extra });
    } catch (e) {
      setError(String(e));
    }
    await onChanged();
    void read();
    setBusy(false);
  }

  const server = instance.server;
  const modded = !!server && ["fabric", "quilt", "forge", "neoforge"].includes(server.provider);
  const address = server ? `${server.lan ? "rete locale" : "127.0.0.1"}:${server.port}` : "";
  const state = STATES[instance.state];

  const tabs: [Panel, string, IconName, boolean][] = [
    ["console", "Console", "console", true],
    ["friends", "Amici", "friends", !!server],
    ["map", "Mappa vera", "map", !!server],
    ["mods", "Mod", "mods", modded],
    ["files", "File", "file", true],
    ["backups", "Backup", "backup", true],
    ["tuner", "Prestazioni", "speed", !!server],
    ["bots", "Aiutanti", "helper", !!server],
  ];

  function open(fix: Fix) {
    if (fix === "backups") setPanel("backups");
    if (fix === "mods") setPanel("mods");
  }

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center gap-3 px-5 pt-4 pb-2">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-3">
            <h2 className="truncate text-xl font-semibold">{instance.name}</h2>
            <span className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-edge bg-slab px-2.5 py-0.5 text-xs">
              <span className={`size-2 rounded-full ${state.dot}`} />
              {state.label}
            </span>
          </div>
          {server && (
            <p className="mt-0.5 flex min-w-0 items-center gap-2 text-xs text-dim">
              <span className="truncate capitalize">
                {server.provider} {server.version} · {server.memoryMb} MB
              </span>
              <button
                className="inline-flex shrink-0 items-center gap-1 hover:text-ink"
                title="Copia l'indirizzo per entrare da questo computer"
                onClick={() => {
                  void navigator.clipboard.writeText(`127.0.0.1:${server.port}`);
                  setCopied(true);
                  setTimeout(() => setCopied(false), 1500);
                }}
              >
                <Icon name="copy" size={12} />
                {copied ? "Copiato" : address}
              </button>
            </p>
          )}
        </div>
        {active ? (
          <>
            <button
              className="ghost text-rust"
              disabled={busy}
              title="Chiude il server di colpo, senza salvare: solo se è bloccato"
              onClick={() => act("instance.kill")}
            >
              Termina
            </button>
            <button className="button px-5 py-2" disabled={busy || instance.state === "stopping"} onClick={() => act("instance.stop")}>
              <Icon name="stop" />
              Ferma
            </button>
          </>
        ) : (
          <>
            <button
              className="ghost text-rust"
              disabled={busy}
              onClick={() => (confirming ? void act("instance.delete") : setConfirming(true))}
              onBlur={() => setConfirming(false)}
            >
              {confirming ? "Confermi? Cancella anche il mondo" : "Elimina"}
            </button>
            <button className="primary px-5 py-2" disabled={busy} onClick={() => act("instance.start")}>
              <Icon name="play" />
              Avvia
            </button>
          </>
        )}
      </header>
      <nav role="tablist" className="flex shrink-0 overflow-x-auto border-b border-edge px-3">
        {tabs
          .filter(([, , , show]) => show)
          .map(([value, label, icon]) => (
            <button key={value} role="tab" aria-selected={panel === value} className="tab" onClick={() => setPanel(value)}>
              <span className="flex max-[1060px]:hidden">
                <Icon name={icon} />
              </span>
              {label}
            </button>
          ))}
      </nav>
      {error && <p className="border-b border-edge px-5 py-2 text-sm text-rust">{error}</p>}
      {server && <ExternalChanges instance={instance} stopped={!active} onChanged={onChanged} />}
      {instance.state === "running" && panel === "console" && <MetricsBar id={instance.id} />}
      {instance.state === "crashed" && (
        <Diagnosis instance={instance} modded={modded} onOpen={open} onChanged={onChanged} />
      )}
      <p className="px-5 pt-3 pb-1 text-xs text-dim">{ABOUT[panel]}</p>
      {panel === "backups" ? (
        <Backups id={instance.id} stopped={!active} />
      ) : panel === "tuner" ? (
        <Tuner id={instance.id} />
      ) : panel === "bots" ? (
        <Bots instance={instance} />
      ) : panel === "map" ? (
        <MapWorld id={instance.id} stopped={!active} />
      ) : panel === "friends" ? (
        <Friends instance={instance} onChanged={onChanged} />
      ) : panel === "files" ? (
        <Files id={instance.id} stopped={!active} />
      ) : panel === "mods" ? (
        <Mods id={instance.id} stopped={!active} />
      ) : (
        <Console lines={lines} running={instance.state === "running"} onCommand={(line) => void act("instance.command", { line })} />
      )}
    </div>
  );
}
