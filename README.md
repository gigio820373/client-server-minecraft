# Cairn – creare e gestire un server Minecraft Java gratis (Windows e Mac)

Cairn crea e gestisce **server Minecraft Java sul tuo computer**, con pulsanti al posto del terminale.
È gratuito, in italiano, per Windows e per Mac. Supporta Vanilla, Paper, Purpur, Folia, Fabric, Quilt, Forge
e NeoForge, l'importazione di modpack, i backup dei mondi e il crossplay con Bedrock (su Paper, con Geyser).

**In English:** Cairn is a free, open source Minecraft Java server manager and launcher for Windows and macOS,
with a graphical interface (currently in Italian).

Il server gira sul tuo computer: quando lo spegni, o il computer va in stop, gli amici non possono entrare.

- [Android (beta)](#android-beta-in-prova)
- [Scarica](#scarica)
- [Installazione](#installazione)
- [Il primo server](#il-primo-server)
- [Far entrare gli amici](#far-entrare-gli-amici)
- [Cosa puoi fare](#cosa-puoi-fare)
- [Problemi comuni](#problemi-comuni)
- [Dati e privacy](#dati-e-privacy)
- [Cosa è stato provato](#cosa-è-stato-provato)

## Schermate

Schermate vere delle due app, con un server Paper di prova in locale.

### Windows

| Console | Gioca con gli amici |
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

## Mappa vera (con Arnis)

Su PC e Mac, "Mappa vera" trasforma un posto reale nel mondo del server: cerchi la città, disegni la zona
sulla mappa e scegli il punto di partenza (fino a 25.000 km², il limite di Arnis; le zone grandi chiedono molto
tempo, memoria e disco). Il file .zip per l'app Android si crea spuntando la casella. Serve un server
Minecraft Java 1.21.4 o più recente.

Crediti: [Arnis](https://github.com/louis-e/arnis) di Louis Erbkamm (louis-e) e collaboratori
(Apache 2.0); dati © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright) (ODbL);
[Building data by the Arnis project](https://tiles.arnisproject.com/entries/v1/TERMS.txt), solo per uso non
commerciale. Arnis è scaricato dalle sue versioni ufficiali e non è modificato.

## Android (beta, in prova)

**Stiamo lavorando alla versione Android.** È un'unica app per telefoni e tablet, che si adatta da sola al
dispositivo. La stiamo ancora testando, ma puoi già provarla:
[scarica l'APK](https://github.com/gigio820373/client-server-minecraft/releases/download/android-beta/Cairn-android-beta.apk) · [note sulla beta](apps/android/RELEASE.md).

## Scarica

**[Vai all'ultima versione](../../releases/latest)** e, in fondo alla pagina, sotto "Assets", prendi **un solo file**:

| Il tuo computer | File da scaricare |
|---|---|
| Windows 10 o 11 a 64 bit (processore Intel o AMD) | `Cairn_..._x64-setup.exe` |
| Mac con chip Apple (M1 o successivo) e macOS 26 o successivo | `Cairn.dmg` |

I file "Source code" contengono il codice: per usare Cairn non servono.
Sui Mac con processore Intel l'app non funziona.

Serve internet per creare un server. Java e il server Minecraft li scarica Cairn dalle fonti ufficiali.
Per far girare un server conviene avere almeno 8 GB di RAM.

`SHA256SUMS.txt` contiene le impronte dei file, per chi vuole controllare che il download sia integro.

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

1. Premi **Nuovo server** (su Windows "Nuovo stack").
2. Scegli il **tipo**:
   - **Vanilla**: Minecraft così com'è.
   - **Paper** o **Purpur**: per i plugin, più leggeri. Paper è la scelta consigliata per iniziare.
   - **Fabric**, **Quilt**, **Forge**, **NeoForge**: per le mod.
   - **Folia**: solo per server con molti giocatori, non accetta i plugin normali.
3. Scegli la **versione** di Minecraft, la stessa con cui giocate.
4. Dai un **nome**. La memoria puoi lasciarla vuota: la sceglie Cairn. La porta va bene `25565`.
5. Leggi e accetta l'[EULA di Minecraft](https://aka.ms/MinecraftEULA), poi premi **Costruisci**.
6. Quando è pronto premi **Avvia** e aspetta che nella console compaia `Done`.
7. In Minecraft Java: **Multigiocatore > Aggiungi server**, indirizzo `localhost`.

Per spegnere usa **Ferma**, che salva il mondo. **Termina** chiude di colpo: usalo solo se il server è bloccato.

## Far entrare gli amici

Apri **Gioca con gli amici** (su Mac la scheda **Amici**).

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
| Auto-Tuner | sceglie memoria e distanze visive in base al computer; puoi bloccare i valori |
| Backup | copie a mano o a intervalli, anche a server acceso, e ripristino |
| File | modificare `server.properties` e le configurazioni a server fermo |
| Importa modpack | `.mrpack`, zip CurseForge, cartelle Prism/MultiMC; le mod solo client vengono messe da parte, non cancellate |
| Mod | rimettere o togliere le mod di un modpack |
| Aiutante in gioco | su Paper e Purpur, si chiama con `/bot`: orto, legna, animali, difesa. Ha regole fisse, non è un'intelligenza artificiale |
| Bot di prova | fino a 10 giocatori finti per vedere se il server regge. Richiede [Node.js](https://nodejs.org) 22 o successivo e scarica circa 550 MB |
| Telegram e Discord | comandare i server dal telefono con un bot creato da te |
| Spazio su disco | quanto occupa Cairn e pulizia dei file riscaricabili |

Dopo un crash Cairn mostra la causa probabile, quando la riconosce. Con CurseForge serve una tua chiave
API gratuita.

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

Tutte le funzioni elencate sono incluse sia su Windows sia su Mac e **dovrebbero funzionare**, ma non
tutte sono state provate dal vivo. È un progetto giovane: **fai un backup** prima di usarlo con un mondo
a cui tieni.

- **Mac**, con un server Paper vero: creazione, avvio e arresto, backup e ripristino, modifica dei file,
  prestazioni, Auto-Tuner, installazione dei plugin Bedrock.
- **Windows**, su un computer di prova di GitHub: compilazione, test automatici, creazione e avvio di un
  server Paper, backup a server acceso, apertura delle schermate. L'installer non è stato provato.
- **Non ancora provati dal vivo**: aiutante in gioco, bot di prova, importazione di modpack sul Mac,
  ingresso di giocatori veri (anche Bedrock), Telegram, Discord, playit.gg, porta sul router.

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
