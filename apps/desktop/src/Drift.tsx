import { useCallback, useEffect, useState } from "react";
import { rpc } from "./api";
import type { Drift, Instance } from "./types";

interface Props {
  instance: Instance;
  stopped: boolean;
  onChanged: () => Promise<void>;
}

/** Changes made outside Cairn, and the offline-mode warning. */
export default function ExternalChanges({ instance, stopped, onChanged }: Props) {
  const [drift, setDrift] = useState<Drift | null>(null);
  const [error, setError] = useState("");

  const load = useCallback(
    () => rpc<Drift>("instance.drift", { instanceId: instance.id }).then(setDrift, (e) => setError(String(e))),
    [instance.id],
  );

  // Files are edited in another window: look again when this one comes back.
  useEffect(() => {
    void load();
    const again = () => void load();
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [load, instance.state, instance.server?.port, instance.server?.lan]);

  async function resolve(key: string, keep: boolean) {
    setError("");
    try {
      await rpc("instance.resolveDrift", { instanceId: instance.id, key, keep });
    } catch (e) {
      setError(String(e));
    }
    await load();
    await onChanged();
  }

  if (!drift || (!drift.offline && drift.changes.length === 0 && !error)) return null;

  return (
    <section className="border-b border-edge px-5 py-2 text-sm">
      {drift.offline && (
        <p className="text-sand">
          online-mode è disattivato: chiunque può entrare con qualsiasi nome. Il server resta solo su questo computer.
        </p>
      )}
      {drift.changes.map((c) => (
        <div key={c.key} className="flex flex-wrap items-center gap-2 py-1">
          <span className="min-w-0 flex-1">
            <code>{c.key}</code> è stato modificato fuori da Cairn: ora «{c.found || "vuoto"}», Cairn aveva «
            {c.expected || "vuoto"}».
          </span>
          {c.canKeep && (
            <button className="button" disabled={!stopped} onClick={() => void resolve(c.key, true)}>
              Tieni la mia modifica
            </button>
          )}
          <button className="button" disabled={!stopped} onClick={() => void resolve(c.key, false)}>
            Ripristina
          </button>
        </div>
      ))}
      {error && <p className="text-rust">{error}</p>}
    </section>
  );
}
