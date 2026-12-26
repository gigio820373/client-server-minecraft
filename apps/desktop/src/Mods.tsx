import { useEffect, useState } from "react";
import { rpc } from "./api";
import type { ModEntry } from "./types";

export default function Mods({ id, stopped }: { id: string; stopped: boolean }) {
  const [mods, setMods] = useState<ModEntry[] | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    rpc<ModEntry[]>("instance.mods", { instanceId: id }).then(setMods, (e) => setError(String(e)));
  }, [id]);

  async function toggle(mod: ModEntry) {
    setError("");
    try {
      setMods(await rpc<ModEntry[]>("instance.setMod", { instanceId: id, file: mod.file, enabled: mod.quarantined }));
    } catch (e) {
      setError(String(e));
    }
  }

  const sorted = [...(mods ?? [])].sort((a, b) => Number(b.quarantined) - Number(a.quarantined));

  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-5 py-3">
      {!stopped && <p className="mb-2 text-xs text-sand">Ferma il server per spostare le mod.</p>}
      {error && <p className="mb-2 text-sm text-rust">{error}</p>}
      {mods?.length === 0 && <p className="text-sm text-dim">Nessuna mod registrata per questo server.</p>}
      <ul className="mx-auto max-w-2xl divide-y divide-edge">
        {sorted.map((m) => (
          <li key={m.file} className="flex items-center gap-3 py-2" data-mod={m.file}>
            <span className={`size-2 shrink-0 rounded-full ${m.quarantined ? "bg-rust" : "bg-moss"}`} />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm" title={m.file}>
                {m.name}
              </span>
              <span className="block text-xs text-dim">
                {m.quarantined ? "in quarantena" : "attiva"}
                {m.reason && ` · ${m.reason}`}
              </span>
            </span>
            <button className="button" disabled={!stopped} onClick={() => void toggle(m)}>
              {m.quarantined ? "Ripristina" : "Metti da parte"}
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
