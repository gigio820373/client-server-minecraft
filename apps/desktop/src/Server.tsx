import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { rpc, useDaemonEvent } from "./api";
import Backups from "./Backups";
import MapWorld from "./MapWorld";
import Bots from "./Bots";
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

/** playit's links open with a click; the app refuses every other address. */
function linked(line: string) {
  return line.split(/(https:\/\/playit\.gg\/[A-Za-z0-9/_-]+)/).map((part, i) =>
    i % 2 ? (
      <button key={i} className="cursor-pointer text-ember underline" onClick={() => void invoke("open_link", { url: part })}>
        {part}
      </button>
    ) : (
      part
    ),
  );
}

/** One plain sentence on what each screen is for. */
const ABOUT = {
  console: "Qui vedi cosa scrive il server. Quando compare \"Done\" è pronto. In basso puoi mandargli un comando.",
  friends: "Per far entrare i tuoi amici: prima ammetti i loro nomi, poi scegli come si collegano.",
  mods: "Aggiunte che cambiano il gioco. Ferma il server prima di aggiungerle o toglierle.",
  files: "I file di configurazione del server. Cairn ne salva una copia prima di ogni modifica.",
  backups: "Copie del mondo. Se qualcosa va storto puoi tornare a una di queste.",
  tuner: "Cairn regola le impostazioni per far andare il server più fluido sul tuo computer.",
  bots: "Aiutanti e giocatori finti: per provare il server o farti dare una mano.",
  map: "Trasforma un posto vero (una città, un quartiere) nel mondo del server.",
};

function lineColour(line: string) {
  if (/(ERROR|FATAL)\]|Exception|^\s+at /.test(line)) return "text-rust";
  if (/WARN\]/.test(line)) return "text-sand";
  if (/Done \(/.test(line)) return "text-moss";
  return "";
}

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

export default function Server({ instance, onChanged }: { instance: Instance; onChanged: () => Promise<void> }) {
  const { lines, read, reset } = useConsole(instance.id);
  const [command, setCommand] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [panel, setPanel] = useState<"console" | "friends" | "mods" | "files" | "backups" | "tuner" | "bots" | "map">("console");
  const box = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const active = instance.state === "running" || instance.state === "stopping";

  useEffect(() => {
    if (follow.current && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [lines, panel]);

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

  function send(event: FormEvent) {
    event.preventDefault();
    if (!command.trim()) return;
    void act("instance.command", { line: command });
    setCommand("");
  }

  const server = instance.server;
  const modded = !!server && ["fabric", "quilt", "forge", "neoforge"].includes(server.provider);

  function open(fix: Fix) {
    if (fix === "backups") setPanel("backups");
    if (fix === "mods") setPanel("mods");
  }

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center gap-3 border-b border-edge px-5 py-3">
        <div className="min-w-48 flex-1">
          <h2 className="truncate font-semibold">{instance.name}</h2>
          <p className="text-xs text-dim">
            {STATES[instance.state].label}
            {server &&
              ` · ${server.provider} ${server.version} · ${server.memoryMb} MB · ${
                server.lan ? "rete locale" : "127.0.0.1"
              }:${server.port}`}
          </p>
        </div>
        <button className="button" onClick={() => setPanel((p) => (p === "backups" ? "console" : "backups"))}>
          {panel === "backups" ? "Torna alla console" : "Backup"}
        </button>
        {server && (
          <button className="button" onClick={() => setPanel((p) => (p === "tuner" ? "console" : "tuner"))}>
            {panel === "tuner" ? "Torna alla console" : "Auto-Tuner"}
          </button>
        )}
        {server && (
          <button className="button" onClick={() => setPanel((p) => (p === "bots" ? "console" : "bots"))}>
            {panel === "bots" ? "Torna alla console" : "Bot di prova"}
          </button>
        )}
        {server && (
          <button className="button" onClick={() => setPanel((p) => (p === "map" ? "console" : "map"))}>
            {panel === "map" ? "Torna alla console" : "Mappa vera"}
          </button>
        )}
        <button className="button" onClick={() => setPanel((p) => (p === "files" ? "console" : "files"))}>
          {panel === "files" ? "Torna alla console" : "File"}
        </button>
        {server && modded && (
          <button className="button" onClick={() => setPanel((p) => (p === "mods" ? "console" : "mods"))}>
            {panel === "mods" ? "Torna alla console" : "Mod"}
          </button>
        )}
        {server && (
          <button
            className="button border-ember! text-ember"
            onClick={() => setPanel((p) => (p === "friends" ? "console" : "friends"))}
          >
            {panel === "friends" ? "Torna alla console" : "Gioca con gli amici"}
          </button>
        )}
        {active ? (
          <>
            <button className="button" disabled={busy || instance.state === "stopping"} onClick={() => act("instance.stop")}>
              Ferma
            </button>
            <button className="button text-rust" disabled={busy} onClick={() => act("instance.kill")}>
              Termina
            </button>
          </>
        ) : (
          <>
            <button className="primary" disabled={busy} onClick={() => act("instance.start")}>
              Avvia
            </button>
            <button
              className="button text-rust"
              disabled={busy}
              onClick={() => (confirming ? void act("instance.delete") : setConfirming(true))}
              onBlur={() => setConfirming(false)}
            >
              {confirming ? "Confermi? Cancella anche il mondo" : "Elimina"}
            </button>
          </>
        )}
      </header>
      {error && <p className="border-b border-edge px-5 py-2 text-sm text-rust">{error}</p>}
      {server && <ExternalChanges instance={instance} stopped={!active} onChanged={onChanged} />}
      {instance.state === "running" && <MetricsBar id={instance.id} />}
      {instance.state === "crashed" && (
        <Diagnosis instance={instance} modded={modded} onOpen={open} onChanged={onChanged} />
      )}
      <p className="border-b border-edge px-5 py-2 text-xs text-dim">{ABOUT[panel]}</p>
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
        <>
      <div
        ref={box}
        onScroll={(e) => {
          const el = e.currentTarget;
          follow.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
        }}
        className="min-h-0 flex-1 overflow-y-auto px-5 py-3 font-mono text-xs leading-5 break-all whitespace-pre-wrap select-text"
        data-testid="console"
      >
        {lines.length === 0 && <p className="text-dim">La console è vuota. Avvia il server.</p>}
        {lines.map((line, i) => (
          <div key={i} className={lineColour(line)}>
            {linked(line)}
          </div>
        ))}
      </div>
      <form onSubmit={send} className="flex gap-2 border-t border-edge p-3">
        <input
          className="field flex-1 font-mono"
          placeholder={instance.state === "running" ? "comando del server…" : "il server è fermo"}
          value={command}
          disabled={instance.state !== "running"}
          onChange={(e) => setCommand(e.target.value)}
        />
        <button className="button" disabled={instance.state !== "running" || !command.trim()}>
          Invia
        </button>
      </form>
        </>
      )}
    </div>
  );
}
