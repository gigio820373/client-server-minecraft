import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react";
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
    <details className="rounded-lg border border-edge bg-slab p-4">
      <summary className="cursor-pointer font-semibold">
        {title} <span className="text-xs font-normal text-dim">— {note}</span>
      </summary>
      <div className="mt-3 space-y-2 text-sm">{children}</div>
    </details>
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
    <div className="min-h-0 flex-1 overflow-y-auto p-6">
      <div className="mx-auto max-w-2xl space-y-3">
        {!running && <p className="text-sm text-sand">Avvia il server: gli amici possono entrare solo mentre è acceso.</p>}
        {message && <p className="text-sm break-words text-sand">{message}</p>}

        <section className="rounded-lg border border-edge bg-slab p-4 text-sm">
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

        <section className="rounded-lg border border-edge bg-slab p-4 text-sm">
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

        <Card title="Tunnel playit.gg" note="gratis e consigliato: niente porte, gli amici non installano nulla">
          <p className="text-xs text-dim">
            Servizio di terzi: il traffico di gioco passa dai suoi server. Il programma e l'account li crei tu. Il
            piano gratuito basta: non serve Premium.
          </p>
          <p>
            Programma:{" "}
            {status.playit.running ? "✔ installato e attivo" : status.playit.installed ? "▲ installato ma fermo" : "○ non installato"}
          </p>
          <ol className="list-decimal space-y-2 pl-5">
            {!status.playit.installed && (
              <li>
                {status.os === "windows" ? (
                  <>Installa: <Copy value="winget install DevelopedMethods.playit" /></>
                ) : (
                  <>Scarica il pacchetto .pkg da <Copy value="https://playit.gg/download" /></>
                )}
              </li>
            )}
            <li>Apri playit e segui il link che mostra, per collegare questo computer al tuo account.</li>
            <li>
              In <b>Tunnels</b> scegli il computer e il tipo <b>Minecraft Java</b> (i tunnel TCP generici sono a
              pagamento), con indirizzo locale <Copy value={`localhost:${port}`} />
            </li>
            <li>Incolla qui l'indirizzo pubblico che ottieni.</li>
          </ol>
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              void run("address", () => rpc("share.saveAddress", { instanceId: id, address }));
            }}
          >
            <input
              className="field flex-1"
              aria-label="Indirizzo del tunnel"
              placeholder="indirizzo dato da playit"
              value={address}
              onChange={(e) => setAddress(e.target.value)}
            />
            <button className="button" disabled={!!busy}>Salva</button>
          </form>
          {status.address && (
            <p>Da dare agli amici: <Copy value={status.address} /></p>
          )}
        </Card>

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
