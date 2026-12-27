import { useState } from "react";
import { rpc } from "./api";

interface Usage {
  serversBytes: number;
  worldsBytes: number;
  backupsBytes: number;
  javaBytes: number;
  unusedJavaBytes: number;
  downloadsBytes: number;
}

const mb = (bytes: number) =>
  bytes >= 1 << 30 ? `${(bytes / (1 << 30)).toFixed(1)} GB` : `${Math.round(bytes / (1 << 20))} MB`;

export default function Storage() {
  const [usage, setUsage] = useState<Usage | null>(null);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);

  async function run(clean: boolean) {
    setBusy(true);
    setNote("");
    try {
      if (clean) {
        const { freedBytes } = await rpc<{ freedBytes: number }>("storage.clean");
        setNote(`Liberati ${mb(freedBytes)}.`);
      }
      setUsage(await rpc<Usage>("storage.get"));
    } catch (e) {
      setNote(String(e));
    }
    setBusy(false);
  }

  return (
    <div className="space-y-1 border-t border-edge p-3 text-xs">
      <button className="text-dim" disabled={busy} onClick={() => (usage ? setUsage(null) : void run(false))}>
        Spazio su disco {usage ? "▾" : "▸"}
      </button>
      {usage && (
        <>
          <p>Server e mondi in uso: {mb(usage.serversBytes)}</p>
          <p>Mondi messi da parte: {mb(usage.worldsBytes)}</p>
          <p>Backup: {mb(usage.backupsBytes)}</p>
          <p>Java: {mb(usage.javaBytes)}</p>
          <p>File scaricati: {mb(usage.downloadsBytes)}</p>
          <button
            className="button"
            disabled={busy || usage.downloadsBytes + usage.unusedJavaBytes === 0}
            onClick={() => void run(true)}
          >
            Libera {mb(usage.downloadsBytes + usage.unusedJavaBytes)}
          </button>
          <p className="text-dim">Toglie solo file che si possono riscaricare. Mondi e backup restano.</p>
        </>
      )}
      {note && <p>{note}</p>}
    </div>
  );
}
