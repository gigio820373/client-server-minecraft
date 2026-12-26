import { useEffect, useState } from "react";
import { rpc } from "./api";
import type { AuditEntry } from "./types";

/** What Cairn changed on this server, newest first. */
export default function History({ id }: { id: string }) {
  const [entries, setEntries] = useState<AuditEntry[]>([]);

  useEffect(() => {
    rpc<AuditEntry[]>("instance.audit", { instanceId: id }).then(setEntries, () => setEntries([]));
  }, [id]);

  if (entries.length === 0) return null;

  return (
    <details className="mt-4">
      <summary className="cursor-pointer text-dim">Cronologia delle modifiche</summary>
      <ul>
        {entries.map((e, i) => (
          <li key={i} className="border-b border-edge py-1 text-xs">
            <span className="text-dim">{new Date(e.at * 1000).toLocaleString("it-IT")}</span> · {e.key}
            {e.old && `: ${e.old} →`} {e.new}
          </li>
        ))}
      </ul>
    </details>
  );
}
