import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { rpc } from "./api";
import type { Instance, RouterCheck, ShareStatus } from "./types";

function Copy({ value }: { value: string }) {
  const [done, setDone] = useState(false);
  return (
    <span className="inline-flex items-center gap-2">
      <code className="rounded bg-ground px-2 py-0.5 font-mono text-ember select-all">{value}</code>
      <button
        className="button py-0.5! text-xs"
        onClick={() => void navigator.clipboard.writeText(value).then(() => setDone(true))}
      >
        {done ? "Copiato" : "Copia"}
      </button>
    </span>
  );
}

function Card({ title, note, children }: { title: string; note: string; children: ReactNode }) {
  return (
    <details className="card">
      <summary className="cursor-pointer font-semibold">
        {title} <span className="text-xs font-normal text-dim">— {note}</span>
      </summary>
      <div className="mt-3 space-y-2 text-sm">{children}</div>
    </details>
  );
}

/** What the pasted text is: only a real public address can be saved. */
function addressKind(text: string): "empty" | "ok" | "secret" | "local" | "wrong" {
  const value = text.trim();
  if (!value) return "empty";
  if (/^[0-9a-f-]{24,}$/i.test(value)) return "secret";
  const host = value.split(":")[0].toLowerCase();
  if (host === "localhost" || host.startsWith("127.") || host.startsWith("192.168.")) return "local";
  return /^[a-z0-9-]+(\.[a-z0-9-]+)+(:\d{1,5})?$/i.test(value) ? "ok" : "wrong";
}

const PROBLEM = {
  secret: "Questo è un codice segreto, non l'indirizzo. Non darlo a nessuno. L'indirizzo ha dei punti, per esempio nome-nome.gl.joinmc.link",
  local: "Questo è l'indirizzo di casa: va scritto dentro playit (passo 3), non qui.",
  wrong: "Non sembra un indirizzo. Copialo da playit con il tasto Copy address: per esempio nome-nome.gl.joinmc.link",
};

function Open({ url, children }: { url: string; children: ReactNode }) {
  return (
    <button className="button" onClick={() => void invoke("open_link", { url })}>
      {children}
    </button>
  );
}

function Step({ number, title, children }: { number: number; title: string; children: ReactNode }) {
  return (
    <li className="flex gap-3">
      <span className="flex size-7 shrink-0 items-center justify-center rounded-full border border-ember font-semibold text-ember">
        {number}
      </span>
      <div className="min-w-0 flex-1 space-y-2">
        <p className="font-semibold">{title}</p>
        {children}
      </div>
    </li>
  );
}

function Invite({ address, version }: { address: string; version?: string }) {
  const invite = `Vieni sul mio server Minecraft Java${version ? ` (versione ${version})` : ""}. Multigiocatore > Aggiungi server > come indirizzo scrivi: ${address}`;
  return (
    <div className="mt-5 space-y-2 rounded-lg border border-moss p-3">
      <p className="font-semibold">Manda questo al tuo amico</p>
      <p><Copy value={address} /></p>
      <p className="text-xs">Messaggio già pronto: <Copy value={invite} /></p>
      <p className="text-xs text-dim">
        Perché entri devono essere accesi il server e playit, e il suo nome va ammesso (punto 1 in alto) se la
        whitelist è attiva.
      </p>
    </div>
  );
}

/** The plugin does it all: turn on, start, one click on the site. */
function Plugin({ status, version, busy, state, error, setPlugin, start }: {
  status: ShareStatus;
  version?: string;
  busy: boolean;
  state: Instance["state"];
  error: string;
  setPlugin: (enabled: boolean) => void;
  start: () => void;
}) {
  const { enabled, claim, address } = status.plugin;
  const off = state === "stopped" || state === "crashed";
  const running = state === "running";
  return (
    <section className="card border-ember! text-sm">
      <h3 className="font-semibold">Un amico da casa sua: modo facile (gratis)</h3>
      <p className="mb-4 text-xs text-dim">
        Cairn aggiunge al server il plugin ufficiale di playit.gg: non installi programmi e il tuo amico non installa
        nulla. Il traffico di gioco passa dai server di playit.
      </p>
      <ol className="space-y-5">
        <Step number={1} title="Attiva">
          {enabled ? (
            <div className="flex items-center gap-3">
              <span className="text-moss">✔ Attivo</span>
              <button className="button text-xs" disabled={state === "stopping" || busy} onClick={() => setPlugin(false)}>Disattiva</button>
            </div>
          ) : (
            <button className="primary" disabled={state === "stopping" || busy} onClick={() => setPlugin(true)}>
              {busy ? "Un momento…" : "Attiva"}
            </button>
          )}
          {running && (
            <p className="text-xs text-dim">
              Il server viene fermato e riavviato da solo: chi sta giocando esce per un momento.
            </p>
          )}
          {error && <p className="break-words text-rust">Non ha funzionato: {error}</p>}
        </Step>
        <Step number={2} title="Avvia il server">
          {running ? (
            <p className="text-moss">✔ Acceso</p>
          ) : (
            <button className="button" disabled={!enabled || !off || busy} onClick={start}>Avvia</button>
          )}
        </Step>
        <Step number={3} title="Collegalo al tuo account playit (solo la prima volta)">
          {claim ? (
            <>
              <Open url={claim}>Collega a playit</Open>
              <p className="text-xs text-dim">Si apre il sito: entra o crea un account gratuito e conferma.</p>
            </>
          ) : (
            <p className="text-xs text-dim">
              {address ? "✔ Già collegato" : enabled && running ? "Aspetto il link dal server…" : "Il pulsante compare qui quando il server è acceso."}
            </p>
          )}
        </Step>
        <Step number={4} title="Prendi l'indirizzo">
          <p className="text-xs text-dim">
            {address ? "✔ Eccolo qui sotto." : "Compare da solo qui sotto: non devi scrivere niente."}
          </p>
        </Step>
      </ol>
      {enabled && address && <Invite address={address} version={version} />}
    </section>
  );
}

function Playit({ status, version, busy, address, setAddress, save, recheck, state, error, setPlugin, start }: {
  state: Instance["state"];
  error: string;
  setPlugin: (enabled: boolean) => void;
  start: () => void;
  status: ShareStatus;
  version?: string;
  busy: boolean;
  address: string;
  setAddress: (value: string) => void;
  save: (value: string) => void;
  recheck: () => void;
}) {
  const [checked, setChecked] = useState(false);
  const kind = addressKind(address);
  const saved = status.address && addressKind(status.address) === "ok" ? status.address : null;
  const { installed, running } = status.playit;
  const manual = (
    <section className="card text-sm">
      <h3 className="font-semibold">Un amico da casa sua con il programma playit (gratis)</h3>
      <p className="mb-4 text-xs text-dim">
        playit è un programma di terzi che ti dà un indirizzo da mandare agli amici. Loro non installano nulla; il
        traffico di gioco passa dai suoi server.
      </p>
      <ol className="space-y-5">
        <Step number={1} title="Installa playit su questo computer">
          <p className={running ? "text-moss" : "text-sand"}>
            {running ? "✔ Installato e acceso" : installed ? "▲ Installato ma spento: aprilo" : "○ Non lo vedo ancora"}
          </p>
          <div className="flex flex-wrap gap-2">
            {!installed && (
              <Open url={status.os === "windows" ? "https://playit.gg/download/windows" : "https://playit.gg/download"}>
                Scarica playit
              </Open>
            )}
            <button
              className="button"
              onClick={() => {
                recheck();
                // The answer is often the same as before: say that the press was heard.
                setChecked(true);
                setTimeout(() => setChecked(false), 2000);
              }}
            >
              {checked ? "✔ Controllato" : "Ricontrolla"}
            </button>
          </div>
        </Step>
        <Step number={2} title="Collega il computer al tuo account playit">
          <p>
            Apri <b>Playit.gg</b> dal menu Start e premi il pulsante o il link che mostra. Si apre il sito: entra o
            crea un account gratuito e conferma.
          </p>
        </Step>
        <Step number={3} title="Crea il tunnel sul sito">
          <p>
            In <b>Tunnels</b> scegli questo computer e il gioco <b>Minecraft Java</b>, controlla che la porta sia{" "}
            <b>{status.port}</b> e premi <b>Create tunnel</b>.
          </p>
          <Open url="https://playit.gg/account/tunnels">Apri la pagina dei tunnel</Open>
          <p className="text-xs text-dim">
            Se chiede l'indirizzo locale: <Copy value={`localhost:${status.port}`} />
          </p>
        </Step>
        <Step number={4} title="Incolla qui l'indirizzo del tunnel">
          <p className="text-xs text-dim">
            Sul tunnel appena creato premi <b>Copy address</b>. Finisce di solito con <b>.joinmc.link</b> o{" "}
            <b>.playit.gg</b>.
          </p>
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              if (kind === "ok" || kind === "empty") save(address.trim());
            }}
          >
            <input
              className="field min-w-0 flex-1"
              aria-label="Indirizzo del tunnel"
              placeholder="nome-nome.gl.joinmc.link"
              value={address}
              onChange={(e) => setAddress(e.target.value)}
            />
            <button className="button" disabled={busy || (kind !== "ok" && kind !== "empty")}>Salva</button>
          </form>
          {kind !== "ok" && kind !== "empty" && <p className="text-rust">{PROBLEM[kind]}</p>}
        </Step>
      </ol>
      {saved && <Invite address={saved} version={version} />}
    </section>
  );
  if (!status.plugin.available) return manual;
  return (
    <>
      <Plugin status={status} version={version} busy={busy} state={state} error={error} setPlugin={setPlugin} start={start} />
      <details>
        <summary className="cursor-pointer text-xs text-dim">Preferisco installare il programma playit</summary>
        <div className="mt-2">{manual}</div>
      </details>
    </>
  );
}

const REACH: Record<RouterCheck["reachability"], string> = {
  direct: "Il router ha l'indirizzo pubblico: aprire la porta può funzionare.",
  carrier_nat: "Sei dietro il CGNAT del provider: aprire la porta NON funzionerà. Usa un tunnel.",
  double_nat: "Il router è dietro un altro router: andrebbero aperti entrambi. Più semplice un tunnel.",
  unknown: "Non posso stabilire se la porta sarà raggiungibile da fuori.",
};

export default function Friends({ instance, onChanged }: { instance: Instance; onChanged: () => Promise<void> }) {
  const [status, setStatus] = useState<ShareStatus | null>(null);
  const [router, setRouter] = useState<RouterCheck | null>(null);
  const [address, setAddress] = useState("");
  const [friend, setFriend] = useState("");
  const [busy, setBusy] = useState("");
  const [message, setMessage] = useState("");
  const [pluginError, setPluginError] = useState("");
  const id = instance.id;
  const running = instance.state === "running";

  const load = useCallback(async () => {
    try {
      const next = await rpc<ShareStatus>("share.status", { instanceId: id });
      setStatus(next);
      setAddress(next.address ?? "");
    } catch (e) {
      setMessage(String(e));
    }
  }, [id]);

  useEffect(() => void load(), [load, instance.state]);

  // The plugin prints its link and address a little after the server starts.
  const waiting = running && !!status?.plugin.enabled && (!!status.plugin.claim || !status.plugin.address);
  useEffect(() => {
    if (!waiting) return;
    const timer = setInterval(() => void load(), 3000);
    return () => clearInterval(timer);
  }, [waiting, load]);

  async function run(label: string, action: () => Promise<unknown>) {
    setBusy(label);
    setMessage("");
    try {
      await action();
    } catch (e) {
      setMessage(String(e));
    }
    await load();
    setBusy("");
  }

  /** The server must be stopped to add or remove a plugin: do it, then put it back. */
  async function switchPlugin(enabled: boolean) {
    setBusy("playit");
    setPluginError("");
    const restart = running;
    try {
      if (restart) {
        await rpc("instance.stop", { instanceId: id });
        await stopped();
      }
      try {
        await rpc("share.setPlayit", { instanceId: id, enabled });
      } finally {
        if (restart) await rpc("instance.start", { instanceId: id });
      }
    } catch (e) {
      setPluginError(String(e));
    }
    await onChanged();
    await load();
    setBusy("");
  }

  async function stopped() {
    for (let second = 0; second < 90; second++) {
      const list = await rpc<Instance[]>("instance.list");
      const state = list.find((other) => other.id === id)?.state;
      if (state === "stopped" || state === "crashed") return;
      await new Promise((done) => setTimeout(done, 1000));
    }
    throw new Error("il server non si è fermato: premi Ferma e riprova");
  }

  if (!status) return <div className="flex-1 p-6 text-sm text-dim">{message || "Controllo la rete…"}</div>;

  const { port, network } = status;
  const firewall = `netsh advfirewall firewall add rule name="Cairn ${port}" dir=in action=allow protocol=TCP localport=${port} profile=private,domain`;
  const command = (line: string) => rpc("instance.command", { instanceId: id, line });

  function allow(event: FormEvent) {
    event.preventDefault();
    void run("whitelist", async () => {
      await command("whitelist on");
      await command(`whitelist add ${friend}`);
      setMessage(`Ho chiesto al server di ammettere ${friend}: l'esito è nella console.`);
      setFriend("");
    });
  }

  /** Listening beyond this computer needs a restart. */
  const lanGate = (body: ReactNode) =>
    status.lan ? (
      body
    ) : (
      <div>
        <p className="mb-2">Ora il server ascolta solo su questo computer.</p>
        <button
          className="button"
          disabled={instance.state !== "stopped" && instance.state !== "crashed"}
          onClick={() => void run("lan", async () => {
            await rpc("instance.setNetwork", { instanceId: id, lan: true });
            await onChanged();
          })}
        >
          Apri alla rete
        </button>
        {running && <span className="ml-2 text-xs text-dim">Prima ferma il server.</span>}
      </div>
    );

  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
      <div className="mx-auto max-w-2xl space-y-3">
        {!running && <p className="text-sm text-sand">Avvia il server: gli amici possono entrare solo mentre è acceso.</p>}
        {message && <p className="text-sm break-words text-sand">{message}</p>}

        <section className="card text-sm">
          <h3 className="mb-1 font-semibold">1 · Ammetti solo i tuoi amici</h3>
          <p className="mb-2 text-xs text-dim">
            Attiva la whitelist prima di dare l'indirizzo. Serve il nome Minecraft esatto, anche il tuo.
          </p>
          <form onSubmit={allow} className="flex gap-2">
            <input
              className="field flex-1"
              aria-label="Nome Minecraft"
              placeholder="Nome Minecraft"
              value={friend}
              onChange={(e) => setFriend(e.target.value.replace(/[^A-Za-z0-9_]/g, "").slice(0, 16))}
            />
            <button className="button" disabled={!running || friend.length < 3 || !!busy}>
              Ammetti
            </button>
          </form>
        </section>

        <section className="card text-sm">
          <h3 className="mb-1 font-semibold">Telefono e console (Bedrock)</h3>
          {!status.crossplay.available && !status.crossplay.enabled ? (
            <p className="text-xs text-dim">Serve un server Paper 1.20.5 o più recente.</p>
          ) : (
            <>
              <p className="mb-2 text-xs text-dim">
                Aggiunge Geyser, Floodgate e ViaVersion, scaricati dai loro siti ufficiali, e disattiva la firma della
                chat (enforce-secure-profile). Chi gioca da Bedrock non ha bisogno di un account Java.
              </p>
              <div className="flex flex-wrap items-center gap-2">
                <button
                  className="button"
                  disabled={running || !!busy}
                  onClick={() => void run("crossplay", () =>
                    rpc("share.setCrossplay", { instanceId: id, enabled: !status.crossplay.enabled }),
                  )}
                >
                  {busy === "crossplay" ? "Un momento…" : status.crossplay.enabled ? "Disattiva" : "Attiva"}
                </button>
                {status.crossplay.enabled && (
                  <button
                    className="button"
                    disabled={running || !!busy}
                    onClick={() => void run("update", () => rpc("share.setCrossplay", { instanceId: id, enabled: true }))}
                  >
                    {busy === "update" ? "Scarico…" : "Aggiorna i plugin"}
                  </button>
                )}
                {running && <span className="text-xs text-dim">Prima ferma il server.</span>}
              </div>
              {status.crossplay.enabled && (
                <label className="mt-3 flex items-center gap-2 font-semibold">
                  <input
                    type="checkbox"
                    checked={status.crossplay.open}
                    disabled={!!busy}
                    onChange={(e) => void run("gate", () =>
                      rpc("share.setBedrock", { instanceId: id, enabled: e.target.checked }),
                    )}
                  />
                  Lascia entrare i giocatori Bedrock (vale subito, anche in partita)
                </label>
              )}
              {status.crossplay.enabled && !status.crossplay.open && (
                <p className="mt-1 text-xs text-dim">Chiuso: chi è dentro da Bedrock viene fatto uscire.</p>
              )}
              {status.crossplay.enabled && (
                <p className="mt-2">
                  Su Bedrock si aggiunge un server con porta <Copy value={String(status.crossplay.port)} />
                  {network && status.lan && <> e indirizzo <Copy value={network.localIp} /></>}. La porta è UDP:
                  accetta la richiesta del firewall. Da fuori casa serve un tunnel o una porta UDP separata.
                </p>
              )}
              {status.crossplay.enabled && !status.lan && (
                <p className="mt-1 text-xs text-sand">Apri il server alla rete (qui sotto) per far entrare gli altri.</p>
              )}
            </>
          )}
        </section>

        <h3 className="pt-2 text-sm font-semibold">2 · Scegli come si collegano</h3>

        <Playit
          status={status}
          version={instance.server?.version}
          busy={!!busy}
          address={address}
          setAddress={setAddress}
          save={(value) => void run("address", () => rpc("share.saveAddress", { instanceId: id, address: value }))}
          recheck={() => void load()}
          state={instance.state}
          error={pluginError}
          setPlugin={(enabled) => void switchPlugin(enabled)}
          start={() => void run("start", async () => {
            await rpc("instance.start", { instanceId: id });
            await onChanged();
          })}
        />

        <p className="pt-2 text-xs text-dim">Altri modi, se playit non ti va:</p>

        <Card title="Tailscale" note="gratis (piano Personal): rete privata, ogni amico la installa">
          {lanGate(
            status.tailscale.ip ? (
              <>
                <p>
                  Dalla pagina Machines di Tailscale usa <b>Share</b> su questo computer e manda il link di invito.
                </p>
                <p>Gli amici entrano con: <Copy value={`${status.tailscale.ip}:${port}`} /></p>
              </>
            ) : (
              <p>
                Tailscale {status.tailscale.installed ? "è installato ma non connesso: accedi e riapri questa scheda." : "non è installato."}
              </p>
            ),
          )}
        </Card>

        <Card title="Stessa rete Wi-Fi" note="gratis: amici in casa tua">
          {lanGate(
            network ? (
              <p>Indirizzo del server: <Copy value={`${network.localIp}:${port}`} /></p>
            ) : (
              <p>Non trovo una connessione di rete.</p>
            ),
          )}
        </Card>

        <Card title="Porta sul router" note="gratis e senza terzi, ma non sempre possibile">
          {lanGate(
            <>
              <p className="text-xs text-sand">Espone il server a tutta Internet: tieni attiva la whitelist.</p>
              <button
                className="button"
                disabled={!!busy}
                onClick={() => void run("router", async () =>
                  setRouter(await rpc<RouterCheck>("share.checkRouter", { instanceId: id, askPublicIp: true })),
                )}
              >
                {busy === "router" ? "Controllo…" : "Controlla il mio router"}
              </button>
              <p className="text-xs text-dim">Per l'indirizzo pubblico interroga api.ipify.org, che vede il tuo IP.</p>
              {router && (
                <>
                  <p>{REACH[router.reachability]}</p>
                  {!router.upnp && <p className="text-xs text-dim">Apertura automatica non disponibile: {router.upnpError}</p>}
                </>
              )}
              {status.routerPortOpen ? (
                <button className="button" disabled={!!busy} onClick={() => void run("close", () => rpc("share.closeRouter", { instanceId: id }))}>
                  Chiudi la porta {status.routerPortOpen}
                </button>
              ) : (
                router?.upnp &&
                router.reachability !== "carrier_nat" && (
                  <button className="primary" disabled={!running || !!busy} onClick={() => void run("open", () => rpc("share.openRouter", { instanceId: id }))}>
                    Apri la porta {port} in automatico (UPnP)
                  </button>
                )
              )}
              {network && (
                <>
                  <p className="pt-2 font-semibold">A mano, se l'automatico non va</p>
                  <p>Apri la pagina del router: <Copy value={`http://${network.gateway}`} /></p>
                  <p>Cerca "Port forwarding", "Virtual server" o "Inoltro porte" e crea una regola:</p>
                  <table className="w-full text-sm">
                    <tbody>
                      {[
                        ["Protocollo", "TCP"],
                        ["Porta esterna (WAN)", String(port)],
                        ["Indirizzo IP interno", network.localIp],
                        ["Porta interna (LAN)", String(port)],
                      ].map(([label, value]) => (
                        <tr key={label} className="border-b border-edge">
                          <td className="py-1 text-dim">{label}</td>
                          <td className="py-1"><Copy value={value} /></td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                  <p className="text-xs text-dim">
                    Nel router riserva l'indirizzo {network.localIp} a questo computer (prenotazione DHCP), o la regola
                    smetterà di funzionare quando cambia.
                  </p>
                </>
              )}
              <p>
                {router?.publicIp ? (
                  <>Gli amici entrano con: <Copy value={`${router.publicIp}:${port}`} /></>
                ) : (
                  "L'indirizzo da dare agli amici compare dopo il controllo del router."
                )}
              </p>
            </>,
          )}
        </Card>

        {status.lan && status.os === "windows" && (
          <p className="text-xs text-dim">
            Se Windows chiede di consentire Java, accetta. Se gli amici non entrano, esegui nel Prompt dei comandi come
            amministratore: <Copy value={firewall} />
          </p>
        )}
      </div>
    </div>
  );
}
