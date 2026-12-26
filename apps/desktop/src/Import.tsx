import { useCallback, useState } from "react";
import { rpc, useTauriEvent } from "./api";
import { JobBar, useJob } from "./useJob";
import type { ModEntry, Review } from "./types";

const LOADERS = ["fabric", "quilt", "forge", "neoforge"];

export default function Import({ connected, onBuilt }: { connected: boolean; onBuilt: (id: string) => void }) {
  const [source, setSource] = useState({ path: "", minecraft: "", loader: "", askModrinth: false });
  const [review, setReview] = useState<Review | null>(null);
  const [excluded, setExcluded] = useState<Record<string, boolean>>({});
  const [target, setTarget] = useState({ name: "", port: 25565, lan: false, acceptEula: false });
  const [key, setKey] = useState("");
  const [keySaved, setKeySaved] = useState(false);
  const [error, setError] = useState("");

  const fail = useCallback((message: string) => setError(message), []);
  const reviewed = useCallback((result: Review) => {
    setReview(result);
    setExcluded(Object.fromEntries(result.mods.map((m) => [m.file, m.quarantined])));
    setTarget((old) => ({ ...old, name: old.name || result.name }));
  }, []);
  const built = useCallback((result: { id: string }) => onBuilt(result.id), [onBuilt]);
  const reading = useJob<Review>(reviewed, fail);
  const building = useJob<{ id: string }>(built, fail);
  const busy = reading.running || building.running;

  useTauriEvent<{ paths: string[] }>("tauri://drag-drop", ({ paths }) => {
    if (!busy && paths[0]) {
      setSource((old) => ({ ...old, path: paths[0] }));
      setReview(null);
    }
  });

  function read() {
    setError("");
    setReview(null);
    void reading.start("modpack.inspect", source);
  }

  function build() {
    if (!review) return;
    setError("");
    const decisions = Object.fromEntries(
      review.mods
        .filter((m) => m.ask || excluded[m.file] !== m.quarantined)
        .map((m) => [m.file, excluded[m.file] ? "exclude" : "keep"]),
    );
    void building.start("modpack.create", { draftId: review.draftId, decisions, ...target });
  }

  async function saveKey() {
    setError("");
    try {
      await rpc("modpack.setCurseforgeKey", { key });
      setKey("");
      setKeySaved(true);
    } catch (e) {
      setError(String(e));
    }
  }

  const groups: [string, string, ModEntry[]][] = review
    ? [
        ["Da decidere", "text-sand", review.mods.filter((m) => m.ask)],
        ["Messe da parte", "text-rust", review.mods.filter((m) => !m.ask && m.quarantined)],
        ["Restano sul server", "text-moss", review.mods.filter((m) => !m.ask && !m.quarantined)],
      ]
    : [];

  return (
    <div className="flex h-full flex-col">
      <div className="min-h-0 flex-1 overflow-y-auto p-6">
        <fieldset disabled={busy} className="mx-auto max-w-2xl space-y-4">
          <section className="rounded-lg border border-edge bg-slab p-4">
            <h3 className="mb-1 font-semibold">1 · Scegli il modpack</h3>
            <p className="mb-3 text-xs text-dim">
              Trascina qui un file .mrpack o .zip, oppure la cartella di un'istanza Prism, MultiMC, ATLauncher o di un server
              pack. Puoi anche incollare il percorso. Niente viene eseguito.
            </p>
            <div className="flex gap-2">
              <input
                className="field min-w-0 flex-1"
                aria-label="Percorso del modpack"
                placeholder="C:\Utenti\…\pacchetto.mrpack"
                value={source.path}
                onChange={(e) => {
                  setSource({ ...source, path: e.target.value });
                  setReview(null);
                }}
              />
              <button className="primary" disabled={!connected || !source.path.trim()} onClick={read}>
                Analizza
              </button>
            </div>
            <label className="mt-3 flex gap-2 text-xs text-dim">
              <input
                type="checkbox"
                checked={source.askModrinth}
                onChange={(e) => setSource({ ...source, askModrinth: e.target.checked })}
              />
              Chiedi a Modrinth quali mod funzionano sui server (gli invia le impronte dei file)
            </label>
            <details className="mt-3 text-xs">
              <summary className="cursor-pointer text-dim">Server pack senza indicazioni, o pacchetto CurseForge</summary>
              <div className="mt-2 flex flex-wrap items-center gap-2">
                <input
                  className="field w-36"
                  aria-label="Versione di Minecraft del pacchetto"
                  placeholder="Versione, es. 1.21.1"
                  value={source.minecraft}
                  onChange={(e) => setSource({ ...source, minecraft: e.target.value.trim() })}
                />
                <select
                  className="field"
                  aria-label="Mod loader"
                  value={source.loader}
                  onChange={(e) => setSource({ ...source, loader: e.target.value })}
                >
                  <option value="">loader del pacchetto</option>
                  {LOADERS.map((l) => (
                    <option key={l}>{l}</option>
                  ))}
                </select>
              </div>
              <p className="mt-3 mb-1 text-dim">
                Per CurseForge serve una tua chiave API gratuita (console.curseforge.com). Resta su questo computer.
              </p>
              <div className="flex gap-2">
                <input
                  type="password"
                  className="field min-w-0 flex-1"
                  aria-label="Chiave API di CurseForge"
                  value={key}
                  onChange={(e) => {
                    setKey(e.target.value);
                    setKeySaved(false);
                  }}
                />
                <button className="button" disabled={!key.trim()} onClick={() => void saveKey()}>
                  {keySaved ? "Salvata" : "Salva chiave"}
                </button>
              </div>
            </details>
          </section>

          {review && (
            <>
              <section className="rounded-lg border border-edge bg-slab p-4">
                <h3 className="font-semibold">2 · Controlla le mod</h3>
                <p className="text-xs text-dim">
                  {review.name} · Minecraft {review.minecraft} · {review.loader} {review.loaderVersion}. Le mod messe da parte
                  non vengono cancellate: le puoi ripristinare quando vuoi.
                </p>
                {review.missing.map((m) => (
                  <p key={m.id + m.requiredBy} className="mt-1 text-xs text-sand">
                    ▲ Manca “{m.id}”, richiesta da “{m.requiredBy}”.
                  </p>
                ))}
                {review.warnings.map((w) => (
                  <p key={w} className="mt-1 text-xs break-words text-sand select-text">
                    ▲ {w}
                  </p>
                ))}
                {groups.map(([title, tone, mods]) =>
                  mods.length === 0 ? null : (
                    <details key={title} open={title !== "Restano sul server"} className="mt-3">
                      <summary className={`cursor-pointer text-sm ${tone}`}>
                        {title} ({mods.length})
                      </summary>
                      <ul className="mt-1 divide-y divide-edge">
                        {mods.map((m) => (
                          <li key={m.file} className="flex items-center gap-3 py-1.5">
                            <span className="min-w-0 flex-1">
                              <span className="block truncate text-sm" title={m.file}>
                                {m.name}
                              </span>
                              {m.reason && <span className="block text-xs text-dim">{m.reason}</span>}
                            </span>
                            <label className="flex shrink-0 gap-1.5 text-xs">
                              <input
                                type="checkbox"
                                aria-label={`Metti sul server ${m.file}`}
                                checked={!excluded[m.file]}
                                onChange={(e) => setExcluded({ ...excluded, [m.file]: !e.target.checked })}
                              />
                              sul server
                            </label>
                          </li>
                        ))}
                      </ul>
                    </details>
                  ),
                )}
              </section>

              <section className="rounded-lg border border-edge bg-slab p-4">
                <h3 className="mb-3 font-semibold">3 · Crea il server</h3>
                <div className="flex flex-wrap items-center gap-3">
                  <input
                    className="field min-w-0 flex-1"
                    aria-label="Nome del server"
                    placeholder="Nome del server"
                    maxLength={60}
                    value={target.name}
                    onChange={(e) => setTarget({ ...target, name: e.target.value })}
                  />
                  <label className="text-sm">
                    Porta{" "}
                    <input
                      type="number"
                      className="field w-28"
                      min={1024}
                      max={65535}
                      value={target.port}
                      onChange={(e) =>
                        setTarget({ ...target, port: Math.min(65535, Math.max(0, Math.trunc(Number(e.target.value)))) })
                      }
                    />
                  </label>
                  <label className="flex gap-2 text-sm">
                    <input type="checkbox" checked={target.lan} onChange={(e) => setTarget({ ...target, lan: e.target.checked })} />
                    Apri alla rete locale
                  </label>
                </div>
                <label className="mt-3 flex gap-2 text-sm">
                  <input
                    type="checkbox"
                    checked={target.acceptEula}
                    onChange={(e) => setTarget({ ...target, acceptEula: e.target.checked })}
                  />
                  <span>
                    Accetto l'EULA di Minecraft <span className="text-dim select-all">https://aka.ms/MinecraftEULA</span>
                  </span>
                </label>
              </section>
            </>
          )}
        </fieldset>
      </div>
      {error && <p className="border-t border-edge px-5 py-2 text-sm break-words whitespace-pre-wrap text-rust">{error}</p>}
      <footer className="flex items-center gap-4 border-t border-edge bg-slab px-5 py-3">
        {reading.running ? (
          <JobBar job={reading.job!} onCancel={reading.cancel} />
        ) : building.running ? (
          <JobBar job={building.job!} onCancel={building.cancel} />
        ) : (
          <>
            <p className="min-w-0 flex-1 text-xs text-dim">
              {review
                ? `${review.mods.filter((m) => !excluded[m.file]).length} mod sul server, ${
                    review.mods.filter((m) => excluded[m.file]).length
                  } da parte.`
                : "L'analisi scarica le mod del pacchetto e ne verifica le impronte."}
            </p>
            <button
              className="primary"
              disabled={!review || !target.name.trim() || !target.acceptEula || !connected}
              onClick={build}
            >
              Crea il server
            </button>
          </>
        )}
      </footer>
    </div>
  );
}
