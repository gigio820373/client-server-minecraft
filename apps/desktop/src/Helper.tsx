import { useCallback, useEffect, useState } from "react";
import { rpc } from "./api";
import HelperSettings from "./HelperSettings";
import type { Instance } from "./types";

export default function Helper({ instance }: { instance: Instance }) {
  const [status, setStatus] = useState<{ available: boolean; enabled: boolean } | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const id = instance.id;

  const load = useCallback(async () => {
    try {
      setStatus(await rpc<{ available: boolean; enabled: boolean }>("helper.get", { instanceId: id }));
    } catch (e) {
      setError(String(e));
    }
  }, [id]);

  useEffect(() => void load(), [load]);

  async function set(enabled: boolean) {
    setBusy(true);
    setError("");
    try {
      await rpc("helper.set", { instanceId: id, enabled });
    } catch (e) {
      setError(String(e));
    }
    await load();
    setBusy(false);
  }

  return (
    <section className="space-y-2 rounded-lg border border-edge bg-slab p-4">
      <h3 className="font-semibold">Aiutante in gioco</h3>
      {status && !status.available && <p className="text-dim">Serve un server Paper o Purpur.</p>}
      {status?.available && (
        <label className="flex items-center gap-2 font-semibold">
          <input type="checkbox" checked={status.enabled} disabled={busy} onChange={(e) => void set(e.target.checked)} />
          Permetti l'aiutante su questo server
        </label>
      )}
      <p className="text-xs text-dim">
        In gioco ogni giocatore scrive <code>/bot</code> per chiamare il suo aiutante e aprire il menu. Coltiva, alleva,
        raccoglie materiali, scava e costruisce con anteprima e conferma, usa fornaci e casse, crea oggetti, difende e
        consiglia cosa fare. Rispetta i permessi del proprietario. La prima volta riavvia il server.
      </p>
      {status?.enabled && <HelperSettings instanceId={id} />}
      {error && <p className="text-rust">{error}</p>}
    </section>
  );
}
