# Cairn

Server Minecraft locali: demone Rust headless e app desktop Tauri. Design in [docs/DESIGN.md](DESIGN.md).

**Stato: Milestone 6 (primo blocco).** Vanilla, Paper, Fabric, Quilt, Forge e NeoForge; import di modpack con
Sanitizer e quarantena; "Gioca con gli amici"; backup, diagnosi e metriche.

## Requisiti
- Rust stable (1.89+), Node 24
- Windows: Visual Studio Build Tools (carico C++) · macOS: Xcode Command Line Tools

## App desktop
```
cd apps/desktop
npm ci
npm run tauri build -- --debug --no-bundle
cd ../..
cargo build --workspace
./target/debug/cairn-desktop
```
L'app avvia il demone se serve. Chiudendo la finestra resta nell'area di notifica; i server
appartengono al demone e restano accesi anche uscendo. In sviluppo: `npm run tauri dev`.

L'interfaccia parla col demone solo attraverso il lato Rust di Tauri: il token non arriva al
JavaScript, e `instance.create` (programmi arbitrari) è riservato alla CLI.

## Modpack
"Importa modpack" accetta `.mrpack`, zip CurseForge, cartelle Prism/MultiMC/ATLauncher e server
pack. Cairn scarica e verifica le mod, poi mostra cosa mette da parte e perché; decidi tu prima di
creare il server. Niente viene cancellato: le mod escluse stanno in `.cairn/quarantine` e si
ripristinano dalla scheda "Mod" a server fermo. Le tue scelte vengono ricordate (`sanitizer.json`).

Il Sanitizer usa, nell'ordine: le tue scelte, le regole in `rules/client-mods.toml`, i metadati
della mod, il bytecode della classe `@Mod` (Forge/NeoForge) e, solo se lo chiedi, Modrinth.
Può sbagliare: se il server non parte, guarda la console e la scheda "Mod".

CurseForge richiede una tua chiave API gratuita (per ora salvata in un file privato nella cartella
dati, non nel portachiavi di sistema). Le mod che l'autore non lascia scaricare a terzi
vengono elencate con il link, da scaricare a mano.

```
./target/debug/cairn modpack import prova pacchetto.mrpack              # solo revisione
./target/debug/cairn modpack import prova pacchetto.mrpack --accept-eula
./target/debug/cairn mods prova                                          # enable|disable <jar>
```

## Backup, crash e metriche
La scheda "Backup" salva il server (mondi, configurazioni, mod) a mano o a intervalli mentre è
acceso: in quel caso Cairn sospende il salvataggio del gioco (`save-off`, `save-all flush`, copia,
`save-on`). Ogni file è conservato una volta sola. Il ripristino richiede il server fermo, verifica
tutto prima di toccare i file e salva prima lo stato attuale. Porta e rete restano quelle scelte in
Cairn. I backup stanno in `snapshots/<id>` nella cartella dati e restano anche se elimini il server.

Dopo un crash l'app mostra la causa probabile. Le regole sono in `rules/diagnostics.toml`; puoi
aggiungerne in un `diagnostics.toml` nella cartella dati. A server acceso si vedono CPU, RAM e
giocatori online.

```
./target/debug/cairn backup prova create "prima delle mod"
./target/debug/cairn backup prova                              # elenco
./target/debug/cairn backup prova restore <id>
./target/debug/cairn backup prova auto 6 10                    # ogni 6 ore, ne tiene 10
./target/debug/cairn diagnose prova                            # anche metrics, memory, port
```

## Giocare con gli amici
Nella scheda del server, "Gioca con gli amici". Tutte le opzioni sono gratuite:

| Opzione | Porte sul router | Gli amici installano | Cairn fa |
|---|---|---|---|
| playit.gg (tunnel "Minecraft Java") | nessuna | nulla | rileva il programma, guida, salva l'indirizzo |
| Tailscale (piano Personal) | nessuna | Tailscale | legge il tuo IP Tailscale |
| Stessa rete Wi-Fi | nessuna | nulla | mostra IP e porta |
| Porta sul router | una TCP | nulla | UPnP su richiesta, valori per farlo a mano, controllo CGNAT |

Cairn non installa i tunnel e non crea account. La porta aperta con UPnP viene chiusa quando il
server si ferma (e comunque scade dopo 12 ore). Attiva sempre la whitelist prima di dare l'indirizzo.

## Protezioni
- Un server con `online-mode=false` ascolta solo su questo computer: avvio in rete, "rete locale" e
  porta sul router vengono rifiutati.
- Prima di spostare una mod viene fatto un backup ("Prima di una modifica"); più modifiche di
  seguito senza riavviare il server ne condividono uno. Ne restano dieci.
- Se `server-ip`, `server-port` o `enable-rcon` vengono cambiati fuori da Cairn, l'app lo segnala:
  si tiene la modifica o si ripristina il valore. Niente viene sovrascritto in silenzio.
- Da 1.8 a 1.18 Cairn applica la
  [correzione Log4Shell indicata da Mojang](https://www.minecraft.net/en-us/article/important-message--security-vulnerability-java-edition).

## Mondi, mappa e amministrazione live

Le guide sono in `docs/arnis-admin/`: `ARNIS.md` (generatore, opzioni, licenze), `MONDI.md` (archivio e cestino), `IMPOSTAZIONI.md`
(`server.properties` e accessi), `PROTOCOLLO.md` (plugin CairnAdmin) e `STATUS.md` (cosa è provato e cosa no).

## Auto-Tuner

Scheda "Auto-Tuner" di un server. In modalità automatica, a ogni avvio Cairn sceglie heap, garbage
collector (G1), distanza visiva e di simulazione in base a core veloci, RAM, numero di mod e profilo
(Eco, Bilanciato, Massime prestazioni). Ogni valore può essere Automatico, Bloccato o in un
Intervallo. I server nuovi partono in automatico; quelli esistenti restano manuali finché non lo
attivi. Una modifica fatta a mano a `server.properties` non viene sovrascritta. Prima di riscriverlo,
Cairn ne tiene una copia in `server.properties.before-tuning`.

Dalla versione 1.20.3, in automatico, Cairn chiede `tick query` ogni minuto e mostra il tempo per
tick. La richiesta e la risposta compaiono nella console.

**Governor** (solo Paper 1.20.3+, da attivare a parte): se il 95% dei tick supera 45 ms due volte di
fila, abbassa prima la simulazione e poi la distanza visiva; quando per qualche minuto resta sotto
30 ms le rialza, mai oltre i valori di avvio. I valori bloccati non si toccano. Aggiunge al server il
plugin `CairnBridge`, che obbedisce solo alla console, e lo toglie se lo disattivi. Il sorgente è in
`crates/daemon/bridge`.

## Bedrock (crossplay)

Scheda "Amici" di un server Paper 1.20.5+: installa Geyser, Floodgate e ViaVersion dai siti
ufficiali, verificando le impronte, e mette `enforce-secure-profile=false` (ripristinato quando
disattivi). Geyser ascolta sulla porta UDP 19132 (o la successiva libera), solo in locale se il server
non è aperto alla rete. L'interruttore "Lascia entrare i giocatori Bedrock" vale subito anche a server
acceso: lo applica il plugin `CairnBridge`, che fa uscire chi è entrato da Bedrock. La porta resta
comunque in ascolto. Installare o togliere i plugin richiede il server fermo.

## Scoperta in rete locale

Un server acceso e aperto alla rete si annuncia da solo (come "Apri in LAN"): chi è nella stessa rete
lo trova in fondo alla lista Multiplayer di Java Edition.

## Bot di prova

Fino a 10 giocatori finti (Mineflayer) che camminano a caso, per vedere come regge il server. Entrano solo in
un server con `online-mode=false` chiuso alla rete: conviene usare un server apposito, perché in quella modalità
i giocatori veri hanno un altro identificativo e non ritrovano il loro inventario. Serve Node.js 22 o più
recente; la libreria (circa 550 MB) si scarica con un clic la prima volta.

## Aiutante in gioco (Paper)

Dalla scheda "Bot di prova" si permette l'aiutante. In gioco `/bot` chiama il proprio e apre il menu a pulsanti
(va bene anche da telefono); un clic destro sull'aiutante fa lo stesso. Ogni ordine ha il suo comando:

| Comando | Cosa fa |
|---|---|
| `segui`, `fermo`, `vieni`, `guardia`, `vai x y z` | si muove con te, aspetta, ti raggiunge, sorveglia o va a un punto |
| `casa`, `torna` | ricorda casa e ci torna |
| `orto` | raccoglie, ripianta, semina, usa la farina d'ossa, coglie zucche e angurie cresciute |
| `punto1`, `punto2`, `campo` | fissa il campo: l'orto resta lì e, con la zappa, zappa la terra vicino all'acqua |
| `legna`, `miniera`, `foglie`, `canne` | alberi veri, minerali in vista, foglie naturali, canne/bambù/cactus lasciando la base |
| `pietra`, `sabbia`, `ghiaia`, `argilla` | solo lontano da blocchi che sembrano costruiti |
| `animali` | tosa, munge (servono secchi), fa riprodurre, raccoglie uova; non uccide mai |
| `raccogli`, `pesca`, `cucina`, `torce`, `recupera` | oggetti a terra, pesca, fornaci, altoforni e affumicatori, luce, roba persa alla morte |
| `cassa`, `prendi`, `zaino`, `dammi`, `ordina` | deposita, rifornisce, mostra, consegna e riordina |
| `assegna`, `dimentica` | la cassa o fornace che guardi; `prendi` e `cucina` usano solo quelle assegnate |
| `crea torcia 16` | ricette del server e materiali dello zaino (banco o tagliapietre vicino se serve) |
| `scava`, `costruisci [blocco]` | svuota o riempie la zona fra `punto1` e `punto2` |
| `galleria 20 [larga] [alta]`, `scala blocco 8`, `ponte blocco 8` | davanti a te |
| `conferma`, `annulla`, `disfa` | scavi e costruzioni partono solo dopo l'anteprima; `disfa` toglie l'ultima costruzione |
| `legna 64`, `coda cassa`, `coda`, `pausa`, `riprendi` | quantità, fino a 10 lavori in fila |
| `tutto`, `attiva nome`, `disattiva nome` | a giro le attività accese: orto, raccogli, animali, cucina, legna, cassa |
| `difesa on/off`, `stato`, `consiglio`, `nome`, `off` | difesa, riepilogo, prossimo passo, nome, congedo |
| `ferma giocatore` | un operatore ferma l'aiutante di un altro |

`/bot` apre il menu a pagine. Difende dai mostri, si allontana dai creeper, avvisa e passa da mangiare. Zaino,
nome, casa, campo, casse assegnate e coda restano salvati; dopo un riavvio la coda aspetta `/bot riprendi`,
scavi e costruzioni vanno riconfermati.

Il server decide in `plugins/CairnBridge/config.yml` (anche dall'app Windows, a server fermo): quanti aiutanti,
distanza di lavoro, blocchi massimi, combattimento, scavo e costruzione, comandi vietati.

Prima di rompere, posare o aprire qualcosa chiede il permesso con gli stessi eventi del proprietario, quindi
rispetta i plugin di protezione che li ascoltano e la protezione dello spawn. Plugin che proteggono in altro modo
non sono coperti. Gli attrezzi si consumano. Le prove automatiche sono in `crates/daemon/bridge/test.sh`.

Limiti: è un venditore ambulante mosso dal plugin, con regole fisse (non è un'intelligenza artificiale). La pesca
è simulata. Non apre i cancelletti. Non prende acqua col secchio. Lavora solo in zone caricate, fino a 9 blocchi
sopra o sotto di sé. Con `disfa` non si recuperano gli scavi.

## Telegram e Discord

Si attivano dall'app (pulsante "Telegram e Discord"), con una procedura guidata: crei un bot tuo
(BotFather su Telegram, sito sviluppatori su Discord), incolli il token in Cairn e colleghi il tuo
account scrivendo al bot il codice mostrato. Il bot risponde solo in privato e solo agli account
collegati. Comandi: `aiuto`, `server`, `usa`, `stato`, `giocatori`, `avvia`, `ferma`, `backup`,
`di`, `whitelist`, `bot` (comanda l'aiutante in gioco) e, solo se lo abiliti, `console`.
Nessuna porta viene aperta. Il token resta in `remote.json`, leggibile solo dal tuo utente.
Funziona finché il computer è acceso e il motore di Cairn è attivo.

## File del server

La scheda "File" modifica le configurazioni (properties, yml, json, toml) a server fermo: prima
salva un backup, rifiuta un testo con errori di formato e non sovrascrive modifiche fatte altrove.

## Purpur e Folia

Si scelgono alla creazione del server come gli altri tipi. Purpur accetta i plugin di Paper (quindi
aiutante, crossplay e controllo delle distanze funzionano); pubblica però solo impronte MD5. Folia è
per server con molti giocatori sparsi e **non** accetta i plugin normali: niente aiutante né crossplay.

## Installer

- Windows: chiudi Cairn e fai doppio clic su `crea-installer.bat`; l'installer finisce in
  `target\release\bundle\nsis`.
- Mac: `bash build-mac.command` produce anche `apps/macos/build/Cairn.dmg`.

Nessuno dei due è firmato ufficialmente: Windows mostra un avviso SmartScreen e su un altro Mac
l'app va autorizzata a mano.

## Riga di comando
```
cargo build --workspace
cargo test --workspace
./target/debug/cairn daemon start
./target/debug/cairn versions paper
# --accept-eula: accetti tu https://aka.ms/MinecraftEULA
./target/debug/cairn server create prova --type paper --version 26.3 --accept-eula
./target/debug/cairn start prova
./target/debug/cairn logs prova --follow
./target/debug/cairn send prova <comando>
./target/debug/cairn stop prova
./target/debug/cairn daemon stop            # --detach lascia i server accesi
```
Il server ascolta solo su `127.0.0.1`; `--lan` lo apre alla rete locale. Altre opzioni:
`--memory <MB>`, `--port`, `--experimental`, `--keep-running`, `--allow-x64` (Windows ARM).
`cairn create <nome> -- <programma> <argomenti>` resta disponibile per processi generici.

`CAIRN_HOME` sposta la cartella dati (default `%LOCALAPPDATA%\Cairn` o
`~/Library/Application Support/Cairn`).

## Crate
`core` tipi · `protocol` messaggi · `platform` trait · `platform-windows`/`platform-macos` ·
`host` selezione adapter · `store` SQLite · `daemon` (`cairnd`) · `shim` (`cairn-shim`) ·
`cli` (`cairn`) · `vault` download verificati e deduplicati · `java` runtime isolati ·
`providers` Vanilla, Paper e mod loader · `modpack` import e Sanitizer · `network` IP, router, tunnel · `client` connessione IPC · `apps/desktop` Tauri e React · `e2e` test di accettazione e server finto.

Test con server reali (scarica centinaia di MB, richiede la tua accettazione dell'EULA):
```
CAIRN_ACCEPT_EULA=1 cargo test -p cairn-e2e --test real_servers -- --ignored --nocapture
```

## Limiti noti
- Backup, diagnosi e metriche (M5) sono provati solo con un server finto su Linux: mai su Windows,
  macOS o con un Minecraft vero.
- I backup non sono compressi. Dall'app si esporta il mondo, non il backup intero.
- Il numero di backup automatici da tenere si cambia solo dalla CLI.
- Con plugin che riscrivono i messaggi, l'elenco dei giocatori può essere incompleto.
- Le versioni sotto 1.8 sono rifiutate. Quelle da 1.8 a 1.18 non sono mai state avviate dal vivo.
- Un tunnel (playit, Tailscale) raggiunge anche un server che ascolta solo in locale: con
  `online-mode=false` l'app avvisa, ma non può bloccarlo.
- Il Governor funziona solo su Paper: Vanilla non ha un comando per le distanze, per Fabric e Forge
  servirebbe una mod. Non ancora provato su un server Paper vero.
- Non regola `spigot.yml`, `bukkit.yml`, i file di Paper e Purpur, né le priorità di sistema; non
  misura il disco né l'alimentazione a batteria; non sceglie ZGC.
- La lettura di `tick query` non è ancora confermata su un server vero.
- Import CurseForge mai provato con una chiave vera; Prism, ATLauncher e server pack mai provati
  con esportazioni vere. Provato dal vivo un solo `.mrpack` (Fabulously Optimized).
- L'analisi del bytecode non legge le mod Fabric.
- Gli installer dei loader scaricano da sé librerie e server Mojang, fuori dal vault.
- Le mod scaricate a mano non compaiono nella scheda "Mod".
- Non si possono aggiungere o aggiornare mod di un server esistente dall'app.
- Su Windows le JVM dei server usano il loopback TCP al posto dei socket AF_UNIX
  (`-Djdk.net.unixdomain.tmpdir`): sotto `AppData` la connessione può fallire.
- Paper scarica da sé il server Mojang e le librerie al primo avvio, fuori dal vault.
- L'app non ha ancora installer, e il demone va compilato accanto all'eseguibile.
- I tipi TypeScript in `apps/desktop/src/types.ts` sono copiati a mano dal protocollo.
- Il Composer copre Core, Versione, Memoria, Rete e Identità; Crossplay e Backup arrivano con le
  rispettive milestone; il loader usa la versione consigliata (`--loader-version` dalla CLI).
- Non ci sono ancora rimozione dei runtime Java né pulizia del vault.
- L'annullamento di un job durante l'estrazione di Java la lascia terminare in background.
- Su macOS, se lo shim muore il server viene terminato dal demone (subito, o al riavvio), non dal kernel.
- Eventuali processi nipoti su macOS vengono chiusi solo con il loro process group.
- Gli eventi non hanno replay: dopo una disconnessione si rilegge con `instance.logs`.
- Il log della console riparte da zero a ogni avvio.

## Mac (Apple Silicon, dall'M1 in poi)

Serve macOS 26 o successivo, Xcode 26 e Rust. Sul Mac, nella cartella del progetto:

    bash build-mac.command

Lo script prova il motore, lo compila, crea `apps/macos/build/Cairn.app` e scrive l'esito in `verifica-mac.log`.

L'app è in SwiftUI con il Liquid Glass di Apple e usa lo stesso motore (`cairnd`) della versione Windows.
Ha le stesse funzioni della versione Windows: console, creazione di server, import dei modpack, mod,
prestazioni, amici, Auto-Tuner, backup, file, aiutante, bot di prova, Telegram e Discord.

Sul Mac, inoltre, il motore impedisce lo stop automatico finché un server è acceso (`caffeinate`) e conta i core
veloci leggendo il nome di ogni livello (M5 Pro e Max non hanno core a basso consumo).


## Licenza
MIT, vedi `LICENSE`. Cairn non è associato a Mojang o Microsoft.
