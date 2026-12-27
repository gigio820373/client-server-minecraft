import { invoke } from "@tauri-apps/api/core";
import { lazy, Suspense, useCallback, useEffect, useState, type ReactNode } from "react";
import { rpc, startDaemon, useDaemonEvent, useTauriEvent } from "./api";
import Composer from "./Composer";
import Fallback from "./Fallback";
import Icon, { type IconName } from "./Icon";
import Storage from "./Storage";
import Server, { STATES } from "./Server";
import type { Instance } from "./types";

const Activity = lazy(() => import("./Activity"));
const Generator = lazy(() => import("./Generator"));

const Import = lazy(() => import("./Import"));
const Remote = lazy(() => import("./Remote"));
const Worlds = lazy(() => import("./Worlds"));

type Page = "new" | "import" | "remote" | "worlds" | "map" | "activity";

/** Gives a `.page` the height of the window, so that it scrolls by itself. */
function Column({ children }: { children: ReactNode }) {
  return <div className="flex h-full flex-col">{children}</div>;
}

export default function App() {
  const [instances, setInstances] = useState<Instance[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [page, setPage] = useState<Page>("new");
  const [connected, setConnected] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");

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
      setNotice((await rpc<{ notice?: string | null }>("system.info")).notice ?? "");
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
      setPage("new");
    },
    [refresh],
  );

  const current = instances.find((i) => i.id === selected);

  const places: [Page, string, IconName][] = [
    ["map", "Generatore mondi", "globe"],
    ["worlds", "I miei mondi", "map"],
    ["activity", "Attività", "speed"],
    ["import", "Importa modpack", "down"],
    ["remote", "Telegram e Discord", "chat"],
  ];

  function show(next: Page) {
    setSelected(null);
    setPage(next);
  }

  return (
    <div className="flex h-full">
      <aside className="flex w-60 shrink-0 flex-col border-r border-edge bg-slab">
        <h1 className="flex items-center gap-2 px-4 pt-4 pb-3 text-lg font-semibold tracking-wide text-ember">
          <Icon name="box" size={22} />
          Cairn
        </h1>
        <button className="primary mx-3 mb-2 py-2" onClick={() => show("new")}>
          <Icon name="plus" />
          Nuovo server
        </button>
        {places.map(([value, label, icon]) => (
          <button
            key={value}
            aria-current={page === value && !current ? "page" : undefined}
            className={`ghost mx-3 ${page === value && !current ? "bg-raised text-ink" : ""}`}
            onClick={() => show(value)}
          >
            <Icon name={icon} />
            {label}
          </button>
        ))}
        <p className="px-4 pt-4 pb-1 text-xs font-semibold tracking-wider text-dim uppercase">I tuoi server</p>
        <nav className="min-h-0 flex-1 space-y-1 overflow-y-auto px-2">
          {instances.length === 0 && <p className="px-2 text-xs text-dim">Ancora nessuno: creane uno.</p>}
          {instances.map((i) => (
            <button
              key={i.id}
              onClick={() => setSelected(i.id)}
              aria-current={i.id === selected}
              className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left transition-colors ${
                i.id === selected ? "bg-raised" : "hover:bg-raised/60"
              }`}
            >
              <span className={`size-2.5 shrink-0 rounded-full ${STATES[i.state].dot}`} title={STATES[i.state].label} />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm font-medium">{i.name}</span>
                <span className="block truncate text-xs text-dim capitalize">
                  {i.server ? `${i.server.provider} ${i.server.version}` : i.live ? `Dal vivo ${i.live.version}` : "processo"}
                </span>
              </span>
            </button>
          ))}
        </nav>
        {connected && <Storage />}
        <button className="ghost mx-2 mb-2 text-xs" onClick={() => void invoke("open_link", { url: "https://ko-fi.com/gigiogi820373" })}>
          <Icon name="cup" size={14} />
          Offrimi un caffè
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
      <main className="flex min-w-0 flex-1 flex-col">
        {notice && (
          <div role="alert" className="flex items-start gap-3 border-b border-edge bg-slab px-5 py-3 text-sm text-sand">
            <p className="min-w-0 flex-1 break-words select-text">{notice}</p>
            <button className="button text-xs" onClick={() => setNotice("")}>
              Ho capito
            </button>
          </div>
        )}
        <div className="min-h-0 flex-1">
          <Fallback key={current?.id ?? page}>
            <Suspense fallback={null}>
              {current ? (
                <Server key={current.id} instance={current} onChanged={refresh} />
              ) : page === "map" ? (
                <Column>
                  <Generator instances={instances} onBuilt={open} />
                </Column>
              ) : page === "worlds" ? (
                <Column>
                  <Worlds instances={instances} />
                </Column>
              ) : page === "activity" ? (
                <Column>
                  <Activity />
                </Column>
              ) : page === "remote" ? (
                <Remote />
              ) : page === "import" ? (
                <Import connected={connected} onBuilt={open} />
              ) : (
                <Composer connected={connected} onBuilt={open} />
              )}
            </Suspense>
          </Fallback>
        </div>
      </main>
    </div>
  );
}
