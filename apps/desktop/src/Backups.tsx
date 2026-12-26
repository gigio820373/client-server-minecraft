import { useCallback, useEffect, useState } from "react";
import { rpc } from "./api";
import History from "./History";
import type { Backup, Backups as Data } from "./types";
import { JobBar, useJob } from "./useJob";

const KINDS: Record<Backup["kind"], string> = {
  manual: "Manuale",
  auto: "Automatico",
  before_restore: "Prima di un ripristino",
  before_change: "Prima di una modifica",
};

const size = (bytes: number) =>
  bytes >= 1024 ** 3 ? `${(bytes / 1024 ** 3).toFixed(1)} GB` : `${(bytes / 1024 ** 2).toFixed(1)} MB`;

export default function Backups({ id, stopped }: { id: string; stopped: boolean }) {
  const [data, setData] = useState<Data | null>(null);
  const [note, setNote] = useState("");
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  /** Backup id and action waiting for a second click. */
  const [confirming, setConfirming] = useState("");

  const refresh = useCallback(async () => {
    try {
      setData(await rpc<Data>("backup.list", { instanceId: id }));
    } catch (e) {
      setError(String(e));
    }
  }, [id]);
  useEffect(() => void refresh(), [refresh]);

  const done = useCallback(() => {
    setMessage("Fatto.");
    void refresh();
  }, [refresh]);
  const failed = useCallback(
    (reason: string) => {
      setError(reason);
      void refresh();
    },
    [refresh],
  );
  const { job, running, start } = useJob<unknown>(done, failed);

  function run(method: string, extra: object) {
    setError("");
    setMessage("");
    void start(method, { instanceId: id, ...extra });
  }

  async function call(method: string, extra: object) {
    setError("");
    try {
      await rpc(method, { instanceId: id, ...extra });
    } catch (e) {
      setError(String(e));
    }
    await refresh();
  }

  function twice(key: string, action: () => void) {
    if (confirming !== key) return setConfirming(key);
    setConfirming("");
    action();
  }

  const policy = data?.policy ?? { everyHours: 0, keep: 10 };

  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4 text-sm">
      <form
        className="mb-3 flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          run("backup.create", { note });
          setNote("");
        }}
      >
        <input className="field flex-1" placeholder="nota (facoltativa)" value={note} onChange={(e) => setNote(e.target.value)} />
        <button className="primary" disabled={running}>
          Fai un backup
        </button>
      </form>
      {running && job && (
        <div className="mb-3 flex items-center gap-3">
          <JobBar job={job} />
        </div>
      )}
      {error && <p className="mb-3 text-rust">{error}</p>}
      {message && <p className="mb-3 text-moss">{message}</p>}

      <label className="mb-4 flex flex-wrap items-center gap-2 text-dim">
        Automatico mentre il server è acceso:
        <select
          className="field"
          value={policy.everyHours}
          onChange={(e) => void call("backup.setPolicy", { everyHours: Number(e.target.value), keep: policy.keep })}
        >
          {[...new Set([0, 1, 3, 6, 12, 24, policy.everyHours])].map((h) => (
            <option key={h} value={h}>
              {h === 0 ? "mai" : `ogni ${h} h`}
            </option>
          ))}
        </select>
        <span>ne tengo {policy.keep}</span>
      </label>

      {!stopped && <p className="mb-3 text-dim">Per ripristinare un backup ferma prima il server.</p>}
      {data?.backups.length === 0 && <p className="text-dim">Nessun backup.</p>}
      <ul>
        {data?.backups.map((b) => (
          <li key={b.id} className="flex flex-wrap items-center gap-3 border-b border-edge py-2">
            <div className="min-w-0 flex-1">
              <p>{new Date(b.createdAt * 1000).toLocaleString("it-IT")}</p>
              <p className="truncate text-xs text-dim">
                {KINDS[b.kind]} · {size(b.bytes)} · {b.files} file{b.note && ` · ${b.note}`}
              </p>
            </div>
            <button
              className="button"
              disabled={!stopped || running}
              onClick={() => twice(`restore ${b.id}`, () => run("backup.restore", { backupId: b.id }))}
            >
              {confirming === `restore ${b.id}` ? "Confermi il ripristino?" : "Ripristina"}
            </button>
            <button
              className="button text-rust"
              disabled={running}
              onClick={() => twice(`delete ${b.id}`, () => void call("backup.delete", { backupId: b.id }))}
            >
              {confirming === `delete ${b.id}` ? "Confermi?" : "Elimina"}
            </button>
          </li>
        ))}
      </ul>
      <History id={id} />
    </div>
  );
}
