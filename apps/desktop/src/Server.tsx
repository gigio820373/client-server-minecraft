import { lazy, Suspense, useCallback, useEffect, useRef, useState } from "react";
import { rpc, useDaemonEvent } from "./api";
import Console, { type Row } from "./Console";
import Icon, { type IconName } from "./Icon";
import Diagnosis, { type Fix } from "./Diagnosis";
import ExternalChanges from "./Drift";
import MetricsBar from "./MetricsBar";
import type { Instance, InstanceState, Logs } from "./types";

// Loaded when opened: most visits only look at the console.
const Backups = lazy(() => import("./Backups"));
const Bots = lazy(() => import("./Bots"));
const Files = lazy(() => import("./Files"));
const Friends = lazy(() => import("./Friends"));
const Live = lazy(() => import("./Live"));
const Mods = lazy(() => import("./Mods"));
const Properties = lazy(() => import("./Properties"));
const Tuner = lazy(() => import("./Tuner"));

export const STATES: Record<InstanceState, { label: string; dot: string }> = {
  stopped: { label: "Fermo", dot: "border-2 border-dim" },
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
  settings: "Le impostazioni del gioco: quali valgono subito e quali dal prossimo avvio, e chi può entrare davvero.",
  live: "Cambia mondi, giocatori e blocchi mentre gli amici continuano a giocare.",
};

/** Follows the log file by offset; events only say when to look again. */
function useConsole(id: string) {
  const [lines, setLines] = useState<Row[]>([]);
  const count = useRef(0);
  const offset = useRef(0);
  const reading = useRef(false);
  const again = useRef(false);

  const read = useCallback(async () => {
    if (reading.current) {
      again.current = true;
      return;
    }
    reading.current = true;
    // Shown together at the end: a long console is drawn once, not per chunk.
    let fresh: string[] = [];
    try {
      for (;;) {
        again.current = false;
        const from = offset.current;
        const logs = await rpc<Logs>("instance.logs", { instanceId: id, fromOffset: from });
        // A reset happened while we were waiting: this answer is stale.
        if (offset.current !== from) {
          fresh = [];
          continue;
        }
        offset.current = logs.nextOffset;
        if (logs.lines.length) fresh = [...fresh, ...logs.lines].slice(-KEPT_LINES);
        else if (!again.current) break;
      }
    } catch {
      // The connection banner already reports an unreachable daemon.
    } finally {
      reading.current = false;
      // Each line keeps its number, so the ones already drawn stay as they are.
      const rows = fresh.map((text) => ({ key: count.current++, text }));
      if (rows.length) setLines((old) => [...old, ...rows].slice(-KEPT_LINES));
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
  const [killing, setKilling] = useState(false);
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

  const { server, live } = instance;
  const modded = !!server && ["fabric", "quilt", "forge", "neoforge"].includes(server.provider);
  const state = STATES[instance.state];

  const tabs: [Panel, string, IconName, boolean][] = [
    ["console", "Console", "console", true],
    ["friends", "Amici", "friends", !!server],
    ["settings", "Impostazioni", "settings", !!server],
    ["live", "Live", "live", !!server],
    ["mods", "Mod", "mods", modded],
    ["files", "File", "file", !live],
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
          {live && (
            <p className="mt-0.5 text-xs text-dim">
              Live One World {live.version} · da questo PC: localhost:{live.port}
              {live.lan ? " · aperto alla rete di casa" : ""}
            </p>
          )}
          {server && (
            <p className="mt-0.5 flex min-w-0 items-center gap-2 text-xs text-dim">
              <span className="truncate capitalize">
                {server.provider} {server.version} · {server.memoryMb} MB
              </span>
              <button
                className="inline-flex shrink-0 items-center gap-1 hover:text-ink"
                title="Copia l'indirizzo per entrare da questo computer. Per gli amici vai nella scheda Amici."
                onClick={() => {
                  void navigator.clipboard.writeText(`localhost:${server.port}`);
                  setCopied(true);
                  setTimeout(() => setCopied(false), 1500);
                }}
              >
                <Icon name="copy" size={12} />
                {copied ? "Copiato" : `da questo PC: localhost:${server.port}`}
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
              onClick={() => {
                if (killing) void act("instance.kill");
                setKilling(!killing);
              }}
              onBlur={() => setKilling(false)}
            >
              {killing ? "Confermi? Non salva il mondo" : "Termina"}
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
      <p className="px-5 pt-3 pb-1 text-xs text-dim">{live && panel === "console" ? "Qui vedi cosa costruisce Arnis. Fermarlo richiede un po': finisce il pezzo di terreno in corso e salva." : ABOUT[panel]}</p>
      <Suspense fallback={<div className="flex-1" />}>
        {panel === "backups" ? (
          <Backups id={instance.id} stopped={!active} />
        ) : panel === "tuner" ? (
          <Tuner id={instance.id} />
        ) : panel === "bots" ? (
          <Bots instance={instance} />
        ) : panel === "settings" ? (
          <Properties id={instance.id} state={instance.state} />
        ) : panel === "live" ? (
          <Live instance={instance} />
        ) : panel === "friends" ? (
          <Friends instance={instance} onChanged={onChanged} />
        ) : panel === "files" ? (
          <Files id={instance.id} stopped={!active} />
        ) : panel === "mods" ? (
          <Mods id={instance.id} stopped={!active} />
        ) : (
          <Console lines={lines} running={instance.state === "running"} onCommand={(line) => void act("instance.command", { line })} />
        )}
      </Suspense>
    </div>
  );
}
