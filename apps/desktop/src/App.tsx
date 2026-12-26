import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { rpc, startDaemon, useDaemonEvent, useTauriEvent } from "./api";
import Composer from "./Composer";
import Import from "./Import";
import Remote from "./Remote";
import Storage from "./Storage";
import Server, { STATES } from "./Server";
import type { Instance } from "./types";

export default function App() {
  const [instances, setInstances] = useState<Instance[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [remote, setRemote] = useState(false);
  const [connected, setConnected] = useState(false);
  const [error, setError] = useState("");

  const refresh = useCallback(async () => {
    try {
      setInstances(await rpc<Instance[]>("instance.list"));
      setConnected(true);
      setError("");
    } catch (e) {
      setConnected(false);
      setError(String(e));
    }
  }, []);

  const connect = useCallback(async () => {
    try {
      await startDaemon();
      await refresh();
    } catch (e) {
      setError(String(e));
    }
  }, [refresh]);

  useEffect(() => void connect(), [connect]);
  useTauriEvent<boolean>("daemon-connection", (up) => (up ? void refresh() : setConnected(false)));
  useDaemonEvent((event) => {
    if (event.topic === "instance.state") void refresh();
  });

  const open = useCallback(
    async (id: string) => {
      await refresh();
      setSelected(id);
      setImporting(false);
      setRemote(false);
    },
    [refresh],
  );

  const current = instances.find((i) => i.id === selected);

  return (
    <div className="flex h-full">
      <aside className="flex w-60 shrink-0 flex-col border-r border-edge bg-slab">
        <h1 className="px-4 py-4 text-lg font-semibold tracking-wide text-ember">Cairn</h1>
        <button
          className="primary mx-3 mb-2"
          onClick={() => {
            setSelected(null);
            setImporting(false);
            setRemote(false);
          }}
        >
          Nuovo stack
        </button>
        <button
          className="button mx-3 mb-3"
          onClick={() => {
            setSelected(null);
            setImporting(true);
            setRemote(false);
          }}
        >
          Importa modpack
        </button>
        <button
          className="button mx-3 mb-3"
          onClick={() => {
            setSelected(null);
            setImporting(false);
            setRemote(true);
          }}
        >
          Telegram e Discord
        </button>
        <nav className="min-h-0 flex-1 overflow-y-auto">
          {instances.map((i) => (
            <button
              key={i.id}
              onClick={() => setSelected(i.id)}
              className={`flex w-full items-center gap-2 px-4 py-2 text-left ${i.id === selected ? "bg-ground" : ""}`}
            >
              <span className={`size-2 shrink-0 rounded-full ${STATES[i.state].dot}`} title={STATES[i.state].label} />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm">{i.name}</span>
                <span className="block truncate text-xs text-dim">
                  {i.server ? `${i.server.provider} ${i.server.version}` : "processo"}
                </span>
              </span>
            </button>
          ))}
        </nav>
        {connected && <Storage />}
        <button
          className="px-4 py-1.5 text-left text-xs text-dim hover:underline"
          onClick={() => void invoke("open_link", { url: "https://ko-fi.com/gigiogi820373" })}
        >
          ☕ Offrimi un caffè
        </button>
        {!connected && (
          <div className="border-t border-edge p-3 text-xs text-rust">
            <p className="mb-2 break-words">Motore non raggiungibile. {error}</p>
            <button className="button" onClick={() => void connect()}>
              Avvia il motore
            </button>
          </div>
        )}
      </aside>
      <main className="min-w-0 flex-1">
        {current ? (
          <Server key={current.id} instance={current} onChanged={refresh} />
        ) : remote ? (
          <Remote />
        ) : importing ? (
          <Import connected={connected} onBuilt={open} />
        ) : (
          <Composer connected={connected} onBuilt={open} />
        )}
      </main>
    </div>
  );
}
