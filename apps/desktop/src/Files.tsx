import { useCallback, useEffect, useState } from "react";
import { rpc } from "./api";

export default function Files({ id, stopped }: { id: string; stopped: boolean }) {
  const [files, setFiles] = useState<{ path: string; size: number }[]>([]);
  const [open, setOpen] = useState("");
  const [saved, setSaved] = useState({ text: "", hash: "" });
  const [text, setText] = useState("");
  const [note, setNote] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const changed = text !== saved.text;

  useEffect(() => {
    rpc<{ path: string; size: number }[]>("files.list", { instanceId: id }).then(setFiles, (e) => setError(String(e)));
  }, [id]);

  const read = useCallback(
    async (path: string) => {
      setError("");
      setNote("");
      try {
        const next = await rpc<{ text: string; hash: string }>("files.read", { instanceId: id, path });
        // The box holds line feeds only; Windows files keep theirs when saved.
        const plain = next.text.replace(/\r\n/g, "\n");
        setSaved({ text: plain, hash: next.hash });
        setText(plain);
        setOpen(path);
        setCrlf(next.text.includes("\r\n"));
      } catch (e) {
        setError(String(e));
      }
    },
    [id],
  );
  const [crlf, setCrlf] = useState(false);

  async function save() {
    setBusy(true);
    setError("");
    setNote("");
    try {
      const { hash } = await rpc<{ hash: string }>("files.write", {
        instanceId: id,
        path: open,
        text: crlf ? text.replace(/\n/g, "\r\n") : text,
        hash: saved.hash,
      });
      setSaved({ text, hash });
      setNote("Salvato. Prima della modifica Cairn ha fatto un backup.");
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  }

  return (
    <div className="flex min-h-0 flex-1">
      <nav className="w-56 shrink-0 overflow-y-auto border-r border-edge p-2">
        {files.length === 0 && <p className="p-2 text-sm text-dim">Nessun file: avvia il server almeno una volta.</p>}
        {files.map((f) => (
          <button
            key={f.path}
            disabled={changed && f.path !== open}
            onClick={() => void read(f.path)}
            className={`block w-full truncate rounded-lg px-2 py-1.5 text-left text-sm ${f.path === open ? "bg-raised text-ember" : "enabled:hover:bg-slab"}`}
            title={f.path}
          >
            {f.path}
          </button>
        ))}
      </nav>
      <div className="flex min-w-0 flex-1 flex-col gap-2 p-3">
        {!stopped && <p className="text-sm text-dim">Ferma il server per modificare i file.</p>}
        {open && (
          <>
            <textarea
              className="field min-h-0 flex-1 resize-none font-mono text-xs"
              spellCheck={false}
              value={text}
              readOnly={!stopped}
              onChange={(e) => setText(e.target.value)}
            />
            <div className="flex items-center gap-2">
              <button className="primary" disabled={!stopped || !changed || busy} onClick={() => void save()}>
                Salva
              </button>
              <button className="button" disabled={!changed || busy} onClick={() => setText(saved.text)}>
                Annulla modifiche
              </button>
              <button className="button" disabled={changed || busy} onClick={() => void read(open)}>
                Ricarica
              </button>
            </div>
          </>
        )}
        {note && <p className="text-sm text-dim">{note}</p>}
        {error && <p className="text-sm text-rust">{error}</p>}
      </div>
    </div>
  );
}
