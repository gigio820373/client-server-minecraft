import { useCallback, useEffect, useState } from "react";
import { rpc } from "./api";
import Helper from "./Helper";
import type { BotsStatus, Instance } from "./types";

export default function Bots({ instance }: { instance: Instance }) {
  const [status, setStatus] = useState<BotsStatus | null>(null);
  const [count, setCount] = useState(3);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const id = instance.id;
  const running = instance.state === "running";
  const stopped = instance.state === "stopped" || instance.state === "crashed";

  const load = useCallback(async () => {
    try {
      setStatus(await rpc<BotsStatus>("bots.status", { instanceId: id }));
    } catch (e) {
      setError(String(e));
    }
  }, [id]);

  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), 2000);
    return () => clearInterval(timer);
  }, [load, instance.state]);

  async function run(method: string, params: object) {
    setBusy(true);
    setError("");
    try {
      await rpc(method, params);
    } catch (e) {
      setError(String(e));
    }
    await load();
    setBusy(false);
  }

  if (!status) return <div className="flex-1 p-6 text-sm text-dim">{error || "Controllo…"}</div>;

  return (
    <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4 text-sm">
      <Helper instance={instance} />
      <h3 className="pt-2 font-semibold">Bot che camminano (prova di carico)</h3>
      <p className="text-dim">
        Giocatori finti che camminano a caso, per vedere come regge il server. Entrano solo in un server di prova: chiuso
        alla rete e senza controllo degli account.
      </p>
      {error && <p className="text-rust">{error}</p>}
      {!status.node && <p className="text-rust">Serve Node.js 22 o più recente (nodejs.org).</p>}
      {status.node && !status.installed && (
        <div className="space-y-1">
          <button className="primary" disabled={busy || status.installing} onClick={() => void run("bots.install", {})}>
            {status.installing ? "Scarico la libreria…" : "Scarica la libreria dei bot (circa 550 MB, da npm)"}
          </button>
          {status.installError && <p className="text-rust">{status.installError}</p>}
        </div>
      )}
      {status.blocker === "lan" && (
        <p className="text-sand">Il server è aperto alla rete: chiudilo (Gioca con gli amici) o usa un server di prova.</p>
      )}
      {status.blocker === "online" && (
        <div className="space-y-1">
          <button
            className="button"
            disabled={busy || !stopped}
            onClick={() => void run("bots.setMode", { instanceId: id, enabled: true })}
          >
            Attiva la modalità prova
          </button>
          <p className="text-xs text-dim">
            {!stopped && "Prima ferma il server. "}Il server non controllerà più gli account: meglio un server apposito,
            perché i giocatori veri non ritrovano il loro inventario finché resta attiva.
          </p>
        </div>
      )}
      {status.blocker === null && (
        <div className="space-y-2">
                    <div className="flex flex-wrap items-center gap-2">
            <label className="flex items-center gap-2">
              Quanti
              <input
                type="number"
                min={1}
                max={status.most}
                value={count}
                onChange={(e) => setCount(Number(e.target.value))}
                className="w-20 rounded border border-edge bg-ground px-2 py-1"
              />
            </label>
            <button
              className="primary"
              disabled={busy || !running || !status.installed || count < 1 || count > status.most}
              onClick={() => void run("bots.start", { instanceId: id, count })}
            >
              Fai entrare i bot
            </button>
            {status.count > 0 && (
              <button className="button" disabled={busy} onClick={() => void run("bots.stop", { instanceId: id })}>
                Falli uscire
              </button>
            )}
            {!running && <span className="text-xs text-dim">Prima avvia il server.</span>}
          </div>
          <button
            className="button text-xs"
            disabled={busy || !stopped}
            onClick={() => void run("bots.setMode", { instanceId: id, enabled: false })}
          >
            Chiudi la modalità prova (a server fermo)
          </button>
        </div>
      )}
      {status.log.length > 0 && (
        <pre className="rounded-lg border border-edge bg-slab p-3 text-xs whitespace-pre-wrap select-text">
          {status.log.join("\n")}
        </pre>
      )}
    </div>
  );
}
