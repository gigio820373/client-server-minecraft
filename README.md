# Cairn – creare e gestire un server Minecraft Java gratis (Windows e Mac)

Cairn crea e gestisce **server Minecraft Java sul tuo computer**, con pulsanti al posto del terminale.
È gratuito, in italiano, per Windows e per Mac, con le app per Android e iPhone in prova. Supporta Vanilla, Paper, Purpur, Folia, Fabric, Quilt, Forge
e NeoForge, l'importazione di modpack, i backup dei mondi e il crossplay con Bedrock (su Paper, con Geyser).

**In English:** Cairn is a free, open source Minecraft Java server manager and launcher for Windows and macOS,
with a graphical interface (currently in Italian).

Il server gira sul tuo computer: quando lo spegni, o il computer va in stop, gli amici non possono entrare.

## Scarica

Scegli il tuo dispositivo e premi il link. Serve **un solo file**.

| Hai... | Scarica qui | Stato |
|---|---|---|
| 🪟 **PC Windows** 10 o 11 (Intel o AMD, 64 bit) | **[⬇ Cairn per Windows](https://github.com/gigio820373/client-server-minecraft/releases/download/v0.5.3/Cairn_0.5.3_x64-setup.exe)** | Pronta |
| 🍎 **Mac** con chip M1 o successivo e macOS 26 | **[⬇ Cairn per Mac](https://github.com/gigio820373/client-server-minecraft/releases/download/v0.5.2/Cairn.dmg)** | Pronta (versione 0.5.2) |
| 🤖 **Telefono o tablet Android** 8 o successivo | **[⬇ Cairn per Android](https://github.com/gigio820373/client-server-minecraft/releases/download/android-beta/Cairn-android-beta.apk)** | Beta |
| 📱 **iPhone o iPad** con iOS 17 o successivo | **[⬇ Cairn per iPhone e iPad](https://github.com/gigio820373/client-server-minecraft/releases/download/ios-beta/Cairn-ios-beta.ipa)** ([come installarlo](apps/ios/RELEASE.md)) | Beta sperimentale |

I file "Source code" contengono il codice: per usare Cairn non servono.
Sui Mac con processore Intel l'app non funziona.

Serve internet per creare un server. Java e il server Minecraft li scarica Cairn dalle fonti ufficiali.
Per far girare un server conviene avere almeno 8 GB di RAM.

`SHA256SUMS.txt` contiene le impronte dei file, per chi vuole controllare che il download sia integro.

Le versioni sono due perché la 0.5.3 corregge un problema che c'era solo su Windows: per il Mac resta buona la 0.5.2.

## In arrivo

Queste novità sono già scritte, ma **non sono ancora nei file da scaricare** qui sopra:

- **Windows:** grafica rinnovata, console con ricerca e comandi rapidi, creazione del server a passi.
- **Aiutante in gioco:** più mestieri, coda dei lavori con pausa e annulla, impostazioni.
- **Android:** app portata al livello di Windows.
- **Mac:** console e impostazioni dell'aiutante come su Windows (ancora nel ramo di prova `mac`).

Cosa cambia, nel dettaglio, e cosa è stato provato: [novità in arrivo](docs/novita/in-arrivo.md).

**Novità della 0.5.0:** mappa vera con [Arnis](#mappa-vera-con-arnis) (un posto reale diventa il tuo mondo),
[telecomando](#telefono-e-tablet) tra computer, telefoni e tablet, e la prima app per iPhone e iPad.
Tutti i dettagli nelle [note della versione](docs/novita/v0.5.0.md).

- [Scarica](#scarica)
- [In arrivo](#in-arrivo)
- [Installazione](#installazione)
- [Il primo server](#il-primo-server)
- [Far entrare gli amici](#far-entrare-gli-amici)
- [Cosa puoi fare](#cosa-puoi-fare)
- [Mappa vera (con Arnis)](#mappa-vera-con-arnis)
- [Telefono e tablet](#telefono-e-tablet)
- [Problemi comuni](#problemi-comuni)
- [Dati e privacy](#dati-e-privacy)
- [Cosa è stato provato](#cosa-è-stato-provato)
- [Offrimi un caffè](#offrimi-un-caffè)

## Schermate

Schermate vere delle due app, con un server Paper di prova in locale. Sono della versione 0.5.3: la grafica
Windows è stata rinnovata dopo.

### Windows

| Console | Amici |
|---|---|
| ![Console](docs/img/windows-console.png) | ![Amici](docs/img/windows-amici.png) |

| Nuovo server | Auto-Tuner |
|---|---|
| ![Nuovo server](docs/img/windows-nuovo-server.png) | ![Auto-Tuner](docs/img/windows-auto-tuner.png) |

| Backup | Telegram e Discord |
|---|---|
| ![Backup](docs/img/windows-backup.png) | ![Telegram e Discord](docs/img/windows-telegram-discord.png) |

### Mac

| Console | Prestazioni |
|---|---|
| ![Console del server](docs/img/console.jpg) | ![Grafici di processore e memoria](docs/img/prestazioni.jpg) |

| Amici | Auto-Tuner |
|---|---|
| ![Whitelist, Bedrock e tunnel](docs/img/amici.jpg) | ![Regolazione automatica](docs/img/auto-tuner.jpg) |

| Backup | Telegram e Discord |
|---|---|
| ![Elenco dei backup](docs/img/backup.jpg) | ![Collegamento dei bot](docs/img/telegram-discord.jpg) |

## Installazione

Le app non hanno una firma a pagamento di Microsoft o Apple, quindi al primo avvio il sistema avvisa.
Scarica Cairn solo da questa pagina.

### Windows

1. Apri il file `.exe` scaricato.
2. Se compare "PC protetto da Windows", premi **Ulteriori informazioni** e poi **Esegui comunque**.
3. Segui l'installazione e apri Cairn dal menu Start.

Chiudendo la finestra, Cairn resta nell'area di notifica vicino all'orologio. Da lì puoi uscire lasciando
i server accesi, oppure fermarli ed uscire.

### Mac

1. Apri `Cairn.dmg` e trascina **Cairn** nella cartella **Applicazioni**.
2. Apri Cairn. Se macOS la blocca, chiudi l'avviso, vai in **Impostazioni di Sistema > Privacy e sicurezza**
   e premi **Apri comunque**.

Chiudendo la finestra, Cairn resta nella barra dei menu in alto. Altri casi sono nella
[guida per Mac](LEGGIMI-MAC.md).

## Il primo server

1. Premi **Nuovo server**.
2. Scegli il **tipo**:
   - **Vanilla**: Minecraft così com'è.
   - **Paper** o **Purpur**: per i plugin, più leggeri. Paper è la scelta consigliata per iniziare.
   - **Fabric**, **Quilt**, **Forge**, **NeoForge**: per le mod.
   - **Folia**: solo per server con molti giocatori, non accetta i plugin normali.
3. Scegli la **versione** di Minecraft, la stessa con cui giocate.
4. Dai un **nome**. La memoria puoi lasciarla vuota: la sceglie Cairn. La porta va bene `25565`.
5. Leggi e accetta l'[EULA di Minecraft](https://aka.ms/MinecraftEULA), poi premi **Crea il server**.
6. Quando è pronto premi **Avvia** e aspetta che nella console compaia `Done`.
7. In Minecraft Java: **Multigiocatore > Aggiungi server**, indirizzo `localhost`.

Per spegnere usa **Ferma**, che salva il mondo. **Termina** chiude di colpo: usalo solo se il server è bloccato.

## Far entrare gli amici

Apri la scheda **Amici**.

Prima di tutto attiva la **whitelist**: scrivi il nome Minecraft esatto di ogni amico, e il tuo, e premi
**Ammetti**. Il server deve essere acceso.

Poi scegli come collegarvi:

| Metodo | Quando usarlo | Cosa serve |
|---|---|---|
| Stessa rete Wi-Fi | amici in casa tua | "Apri alla rete", poi date l'indirizzo mostrato |
| [playit.gg](https://playit.gg) | amici lontani, il modo più semplice | programma e account playit, creati da te |
| [Tailscale](https://tailscale.com) | gruppo ristretto, rete privata | Tailscale installato da te e dagli amici |
| Porta sul router | senza servizi di terzi | accesso al router; non funziona con il CGNAT |

"Apri alla rete" si può usare solo a server fermo. Con playit.gg il traffico passa dai loro server.
Aprire la porta sul router espone il server a tutta Internet: tieni sempre la whitelist.

**Telefono e console (Bedrock)**, solo su Paper 1.20.5 o successivo: a server fermo premi **Attiva**.
Cairn installa Geyser, Floodgate e ViaVersion dai siti ufficiali. La porta è UDP, di solito `19132`.

## Cosa puoi fare

| Funzione | A cosa serve |
|---|---|
| Console | leggere cosa succede e mandare comandi (`op`, `gamemode`, `say`…) |
| Prestazioni | processore, memoria, tempo per tick e giocatori online |
| Auto-Tuner (su Windows scheda Prestazioni) | sceglie memoria e distanze visive in base al computer; puoi bloccare i valori |
| Backup | copie a mano o a intervalli, anche a server acceso, e ripristino |
| File | modificare `server.properties` e le configurazioni a server fermo |
| Importa modpack | `.mrpack`, zip CurseForge, cartelle Prism/MultiMC; le mod solo client vengono messe da parte, non cancellate |
| Mod | rimettere o togliere le mod di un modpack |
| Aiutante in gioco | su Paper e Purpur, si chiama con `/bot`: raccoglie, coltiva, alleva, costruisce, crea oggetti e difende, senza risorse dal nulla. Ha regole fisse, non è un'intelligenza artificiale |
| Aiutanti e bot di prova | fino a 10 giocatori finti per vedere se il server regge. Richiede [Node.js](https://nodejs.org) 22 o successivo e scarica circa 550 MB |
| Mappa vera | un posto reale diventa il mondo del server, con il punto di partenza che scegli tu ([dettagli](#mappa-vera-con-arnis)) |
| Telecomando | comandare i server da un altro computer, telefono o tablet della stessa rete ([dettagli](#telefono-e-tablet)) |
| Telegram e Discord | comandare i server dal telefono con un bot creato da te |
| Spazio su disco | quanto occupa Cairn e pulizia dei file riscaricabili |

Dopo un crash Cairn mostra la causa probabile, quando la riconosce. Con CurseForge serve una tua chiave
API gratuita.

## Mappa vera (con Arnis)

Su PC e Mac, nel server premi **Mappa vera**:

1. cerca la città, oppure muovi la mappa;
2. **Disegna la zona**: tieni premuto e trascina;
3. **Punto di partenza**: clicca dove vuoi comparire (se non lo metti, parti al centro);
4. a server fermo, premi **Crea la mappa**.

Puoi rifarla quando vuoi: il mondo di prima viene messo da parte, non cancellato. Il limite è quello di
Arnis, 25.000 km², ma già oltre i 200 km² servono più di 6 GB di memoria e molto tempo: comincia con pochi
km². Serve un server Minecraft Java 1.21.4 o più recente. Spuntando la casella, Cairn crea anche un file
.zip nei Download da aprire nell'app Android con "Importa mondo".

Crediti: [Arnis](https://github.com/louis-e/arnis) di Louis Erbkamm (louis-e) e collaboratori
(Apache 2.0); dati © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright) (ODbL);
[Building data by the Arnis project](https://tiles.arnisproject.com/entries/v1/TERMS.txt), solo per uso non
commerciale. Arnis è scaricato dalle sue versioni ufficiali e non è modificato. Una traduzione italiana
dell'interfaccia di Arnis è in [docs/arnis-it](docs/arnis-it).

## Telefono e tablet

**Android (beta, in prova).** Un'unica app per telefoni e tablet, che si adatta da sola al dispositivo:
crea e gestisce server sul telefono, mostra come sta andando il server, fa da telecomando e importa i mondi
creati con "Mappa vera".
[Scarica l'APK](https://github.com/gigio820373/client-server-minecraft/releases/download/android-beta/Cairn-android-beta.apk) · [note sulla beta](apps/android/RELEASE.md).

**iPhone e iPad (beta sperimentale).** Telecomando per i server del computer e un server Vanilla
sperimentale dentro il dispositivo. Si installa con SideStore o AltStore, non dall'App Store.
[Scarica l'IPA](https://github.com/gigio820373/client-server-minecraft/releases/download/ios-beta/Cairn-ios-beta.ipa) · [note sulla beta](apps/ios/RELEASE.md).

**Telecomando.** Sul dispositivo con i server (PC, Mac o tablet Android) attiva il telecomando: compare un
codice. Sull'altro dispositivo inserisci indirizzo e codice. Funziona solo nella stessa rete, è spento
finché non lo attivi e un nuovo codice disattiva quello vecchio.

## Problemi comuni

| Problema | Cosa fare |
|---|---|
| "port is already in use" | un altro programma, o un altro server, usa la porta: cambiala |
| Gli amici non entrano | server acceso? "Apri alla rete" fatto? whitelist giusta? stessa versione di Minecraft? |
| Il server si chiude da solo | guarda la console e il riquadro con la causa; se hai appena aggiunto mod, controlla la scheda Mod |
| Lag | scegli il profilo giusto in Auto-Tuner, riduci la distanza visiva, chiudi altri programmi |
| "Motore non raggiungibile" | premi **Avvia il motore** |

## Dati e privacy

Server, mondi e backup stanno sul tuo computer:

- Windows: `%LOCALAPPDATA%\Cairn`
- Mac: `~/Library/Application Support/Cairn`

Cairn scarica Java, server e plugin dai rispettivi siti. Il controllo del router chiede il tuo indirizzo
pubblico ad `api.ipify.org`; l'importazione può interrogare Modrinth, solo se lo chiedi. Il file
`remote.json` contiene i token dei tuoi bot: **non mandarlo a nessuno**.

Disinstallando l'app, la cartella dei dati resta. Cancellala solo se vuoi perdere mondi e backup.

## Cosa è stato provato

È un progetto giovane: **fai un backup** prima di usarlo con un mondo a cui tieni.

- **Windows: tutte le funzioni provate dal vivo e funzionanti**, dall'installazione alla creazione dei
  server, amici (anche lontani e Bedrock), aiutante in gioco, bot di prova, Telegram, Discord, backup,
  Auto-Tuner e mappa vera con Arnis. La nuova grafica e il nuovo aiutante, arrivati dopo, sono provati solo in
  automatico.
- **Android (beta)**: server creato su un tablet e raggiunto dal PC nella stessa rete.
- **Mac**, con un server Paper vero: creazione, avvio e arresto, backup e ripristino, modifica dei file,
  prestazioni, Auto-Tuner, installazione dei plugin Bedrock. Le altre funzioni sono le stesse di Windows,
  ma sul Mac non sono ancora state provate dal vivo.
- **Telecomando**: provato in automatico tra il motore del computer, l'app Android e il codice iPhone; non
  ancora tra un telefono e un computer veri.
- **iPhone e iPad (beta sperimentale)**: l'app si compila, ma non è ancora stata aperta su un dispositivo vero.

Se qualcosa non va apri una [segnalazione](../../issues), scrivendo sistema, versione di Minecraft e cosa
dice la console.

## Per chi sviluppa

Requisiti, comandi e architettura sono in [docs/SVILUPPO.md](docs/SVILUPPO.md).

## Offrimi un caffè

Cairn è gratuito. Se ti è utile e ti va, puoi [offrirmi un caffè su Ko-fi](https://ko-fi.com/gigiogi820373).
È un contributo libero: non sblocca funzioni in più.

## Licenza e note

Codice rilasciato con licenza MIT (vedi [LICENSE](LICENSE)).

Cairn non è un prodotto ufficiale Minecraft. Non è approvato né associato a Mojang o Microsoft.
