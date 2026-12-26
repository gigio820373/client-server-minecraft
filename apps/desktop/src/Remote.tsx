import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { rpc } from "./api";

type Service = "telegram" | "discord";
interface Account {
  configured: boolean;
  name?: string;
  online?: boolean;
  error?: string | null;
  people?: { id: string; name: string }[];
}
interface Status {
  telegram: Account;
  discord: Account;
  console: boolean;
  notices: boolean;
}
interface Pairing {
  code: string;
  url: string;
  invite: string | null;
  seconds: number;
}

const Open = ({ url, children }: { url: string; children: ReactNode }) => (
  <button className="button" onClick={() => void invoke("open_link", { url })}>
    {children}
  </button>
);

const Step = ({ n, title, children }: { n: number; title: string; children: ReactNode }) => (
  <div className="flex gap-3">
    <span className="flex size-6 shrink-0 items-center justify-center rounded-full bg-ember text-sm font-semibold text-ground">
      {n}
    </span>
    <div className="min-w-0 flex-1 space-y-2">
      <p className="font-semibold">{title}</p>
      {children}
    </div>
  </div>
);

export default function Remote() {
  const [status, setStatus] = useState<Status | null>(null);
  const [error, setError] = useState("");

  const load = useCallback(async () => {
    try {
      setStatus(await rpc<Status>("remote.get"));
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), 2000);
    return () => clearInterval(timer);
  }, [load]);

  const options = (console: boolean, notices: boolean) =>
    void rpc("remote.options", { console, notices }).then(load, (e) => setError(String(e)));

  return (
    <div className="h-full space-y-4 overflow-y-auto p-6">
      <div>
        <h2 className="text-xl font-semibold">Comanda Cairn dal telefono</h2>
        <p className="text-sm text-dim">
          Con un bot tuo, gratuito. Risponde solo a chi scrive il codice mostrato qui, e non apre porte. Funziona
          finché questo computer è acceso con Cairn attivo.
        </p>
      </div>
      <PhoneLink />
      {status && (
        <>
          <Card service="telegram" account={status.telegram} reload={load} />
          <Card service="discord" account={status.discord} reload={load} />
          <section className="space-y-2 rounded-lg border border-edge bg-slab p-4">
            <h3 className="font-semibold">Opzioni</h3>
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={status.notices} onChange={(e) => options(status.console, e.target.checked)} />
              Avvisami quando un server si accende, si spegne o si blocca
            </label>
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={status.console} onChange={(e) => options(e.target.checked, status.notices)} />
              Permetti qualsiasi comando di console
            </label>
            {status.console && (
              <p className="text-xs text-rust">
                Chi è collegato può fare tutto, anche darsi i permessi di amministratore. Attivalo solo per te.
              </p>
            )}
          </section>
        </>
      )}
      {error && <p className="text-rust">{error}</p>}
    </div>
  );
}

function Card({ service, account, reload }: { service: Service; account: Account; reload: () => Promise<void> }) {
  const [token, setToken] = useState("");
  const [pairing, setPairing] = useState<(Pairing & { until: number }) | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const telegram = service === "telegram";
  const title = telegram ? "Telegram" : "Discord";
  const people = account.people ?? [];

  async function run(work: () => Promise<void>) {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(String(e));
    }
    await reload();
    setBusy(false);
  }

  const connect = () =>
    run(async () => {
      await rpc("remote.connect", { service, token });
      setToken("");
    });
  const pair = () =>
    run(async () => {
      const next = await rpc<Pairing>("remote.pair", { service });
      setPairing({ ...next, until: Date.now() + next.seconds * 1000 });
    });

  // A used or expired code disappears by itself.
  const [known, setKnown] = useState(people.length);
  useEffect(() => {
    if (people.length > known) setPairing(null);
    setKnown(people.length);
  }, [people.length, known]);
  const code = pairing && pairing.until > Date.now() ? pairing : null;

  return (
    <section className="space-y-4 rounded-lg border border-edge bg-slab p-4">
      <h3 className="flex items-center gap-2 font-semibold">
        {title}
        {account.configured && (
          <span className="text-xs font-normal text-dim">
            @{account.name} · {account.online ? "collegato" : "in attesa di collegamento"}
          </span>
        )}
      </h3>
      {account.error && <p className="text-sm text-rust">{account.error}</p>}

      {!account.configured && (
        <>
          <Step n={1} title="Crea il tuo bot">
            {telegram ? (
              <>
                <p className="text-sm text-dim">
                  Apri BotFather, scrivi <code>/newbot</code>, scegli un nome e un nome utente che finisce per “bot”.
                </p>
                <Open url="https://t.me/BotFather">Apri BotFather</Open>
              </>
            ) : (
              <>
                <p className="text-sm text-dim">
                  Premi “New Application”, dai un nome, poi vai nella scheda “Bot” e premi “Reset Token”.
                </p>
                <Open url="https://discord.com/developers/applications">Apri il sito sviluppatori</Open>
              </>
            )}
          </Step>
          <Step n={2} title="Incolla qui il token">
            <p className="text-sm text-dim">È la chiave del bot: non darla a nessuno. Resta solo su questo computer.</p>
            <div className="flex gap-2">
              <input
                type="password"
                className="min-w-0 flex-1"
                value={token}
                autoComplete="off"
                onChange={(e) => setToken(e.target.value)}
              />
              <button className="primary" disabled={busy || !token.trim()} onClick={() => void connect()}>
                Controlla e salva
              </button>
            </div>
          </Step>
        </>
      )}

      {account.configured && (
        <>
          {!telegram && people.length === 0 && (
            <Step n={3} title="Porta il bot in un tuo server Discord">
              <p className="text-sm text-dim">
                Se non ne hai uno, crealo con il “+” a sinistra in Discord. Poi invita il bot.
              </p>
              {code?.invite ? <Open url={code.invite}>Invita il bot</Open> : <p className="text-sm text-dim">Premi prima “Mostra il codice”.</p>}
            </Step>
          )}
          <Step n={telegram ? 3 : 4} title={people.length ? "Collega un'altra persona" : "Collega il tuo account"}>
            {!code && (
              <button className="primary" disabled={busy} onClick={() => void pair()}>
                Mostra il codice
              </button>
            )}
            {code && (
              <>
                <p className="text-sm text-dim">
                  {telegram
                    ? "Premi il pulsante e poi “Avvia” nella chat. In alternativa scrivi il codice al bot."
                    : "Nel tuo server, clicca il bot nella lista dei membri e scrivigli il codice in privato."}
                </p>
                <p className="select-all font-mono text-2xl tracking-widest">{code.code}</p>
                <div className="flex gap-2">
                  <Open url={code.url}>Apri {title}</Open>
                  <button className="button" onClick={() => void navigator.clipboard.writeText(telegram ? code.url : code.code)}>
                    {telegram ? "Copia il link" : "Copia il codice"}
                  </button>
                </div>
                <p className="text-xs text-dim">Vale 10 minuti e per una persona sola.</p>
              </>
            )}
          </Step>
          {people.length > 0 && (
            <div className="space-y-1">
              <p className="text-sm font-semibold">Chi può comandare</p>
              {people.map((p) => (
                <div key={p.id} className="flex items-center justify-between text-sm">
                  <span>{p.name}</span>
                  <button className="button" onClick={() => void run(() => rpc("remote.unlink", { service, id: p.id }))}>
                    Scollega
                  </button>
                </div>
              ))}
              <p className="text-xs text-dim">
                Scrivi “aiuto” al bot per vedere i comandi: server, avvia, ferma, stato, giocatori, backup, di,
                whitelist, bot.
              </p>
            </div>
          )}
          <button className="button" disabled={busy} onClick={() => void run(() => rpc("remote.disconnect", { service }))}>
            Rimuovi il bot da Cairn
          </button>
        </>
      )}
      {error && <p className="text-rust">{error}</p>}
    </section>
  );
}

interface LinkStatus {
  enabled: boolean;
  code: string;
  address: string | null;
  error: string | null;
}

/** The Cairn app on a phone or tablet, on the same network. Off until asked. */
function PhoneLink() {
  const [link, setLink] = useState<LinkStatus | null>(null);
  const [error, setError] = useState("");
  const call = useCallback(
    (method: string, params: object = {}) =>
      rpc<LinkStatus>(method, params).then(setLink, (e) => setError(String(e))),
    [],
  );
  useEffect(() => void call("link.get"), [call]);
  if (!link) return error ? <p className="text-rust">{error}</p> : null;
  return (
    <section className="space-y-2 rounded-lg border border-edge bg-slab p-4">
      <h3 className="font-semibold">App Cairn su telefono o tablet</h3>
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={link.enabled} onChange={(e) => void call("link.set", { enabled: e.target.checked })} />
        Permetti il telecomando dalla stessa rete
      </label>
      {link.enabled && (
        <>
          <p className="text-sm">Indirizzo: {link.address ?? "nessuna rete"}</p>
          <p className="select-all font-mono text-2xl">{link.code}</p>
          <p className="text-xs text-dim">
            Solo stato, log, avvia e ferma. Se il firewall chiede il permesso, consenti solo le reti private.
          </p>
          <button className="button" onClick={() => void call("link.newCode")}>Nuovo codice (scollega tutti)</button>
        </>
      )}
      {link.error && <p className="text-rust">{link.error}</p>}
    </section>
  );
}
