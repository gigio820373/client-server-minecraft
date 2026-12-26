import { useCallback, useEffect, useState } from "react";
import { rpc } from "./api";

/** Written by the plugin the first time the server runs with the helper on. */
const FILE = "plugins/CairnBridge/config.yml";

const NUMBERS = [
  ["max-aiutanti", "Aiutanti insieme", 0, 100],
  ["raggio", "Distanza di lavoro (blocchi)", 8, 48],
  ["blocchi-massimi", "Blocchi per scavo o costruzione", 1, 4096],
  ["animali-massimi", "Animali per specie", 2, 64],
] as const;

const SWITCHES = [
  ["combattimento", "Combattono i mostri"],
  ["scavo-e-costruzione", "Possono scavare e costruire"],
] as const;

const line = (key: string) => new RegExp(`^${key}:[ \\t]*([^#\\r\\n]*)`, "m");

export default function HelperSettings({ instanceId }: { instanceId: string }) {
  const [file, setFile] = useState<{ text: string; hash: string } | null>(null);
  const [text, setText] = useState("");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      const next = await rpc<{ text: string; hash: string }>("files.read", { instanceId, path: FILE });
      setFile(next);
      setText(next.text);
    } catch {
      setFile(null);
    }
  }, [instanceId]);

  useEffect(() => void load(), [load]);

  if (!file) {
    return <p className="text-xs text-dim">Le impostazioni compaiono dopo il primo avvio con l'aiutante permesso.</p>;
  }

  const value = (key: string) => line(key).exec(text)?.[1].trim() ?? "";
  const change = (key: string, next: string) => setText(text.replace(line(key), `${key}: ${next}`));

  async function save() {
    if (!file) return;
    setBusy(true);
    setMessage("");
    try {
      await rpc("files.write", { instanceId, path: FILE, text, hash: file.hash });
      await load();
      setMessage("Salvato.");
    } catch (e) {
      setMessage(String(e));
    }
    setBusy(false);
  }

  return (
    <div className="space-y-2 text-sm">
      {NUMBERS.map(([key, label, min, max]) => (
        <label key={key} className="flex items-center justify-between gap-3">
          {label}
          <input
            type="number"
            min={min}
            max={max}
            value={value(key)}
            onChange={(e) => change(key, e.target.value.replace(/[^0-9]/g, ""))}
            className="w-24 rounded border border-edge bg-transparent px-2 py-1"
          />
        </label>
      ))}
      {SWITCHES.map(([key, label]) => (
        <label key={key} className="flex items-center gap-2">
          <input type="checkbox" checked={value(key) !== "false"} onChange={(e) => change(key, String(e.target.checked))} />
          {label}
        </label>
      ))}
      <button
        disabled={busy || text === file.text}
        onClick={() => void save()}
        className="rounded border border-edge px-3 py-1 font-semibold disabled:opacity-50"
      >
        Salva impostazioni
      </button>
      <p className="text-xs text-dim">Per salvare da qui il server deve essere fermo.</p>
      {message && <p className="text-dim">{message}</p>}
    </div>
  );
}
