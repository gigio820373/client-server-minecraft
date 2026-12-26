# Miglioramento del client: stato del lavoro

Punto di partenza: `main` a `ddc9bc3`. I tre rami si chiamano `private/...` ma questo repository è **pubblico**: tutti li
possono vedere. Non sono uniti a `main`.

| Piattaforma | Ramo | Codice | Test automatici | Build | Provata su |
|---|---|---|---|---|---|
| Windows | `private/windows-client-improvements` | fatto | superati | installer non firmato | un PC Windows 11, anche con server Vanilla e Paper veri |
| macOS | `private/macos-client-improvements` | fatto | solo analisi del motore Rust e sintassi Swift | **non eseguita**: serve un Mac | no |
| Android | `private/android-client-improvements` | fatto | superati | APK con chiave di prova | emulatore Android 13 con server Paper e Fabric veri, non un telefono |

Dettagli: `WINDOWS.md`, `MACOS.md` e `ANDROID.md`, ognuno nel proprio ramo.

## Come riprendere

1. **GitHub Actions:** ogni ramo avvia solo il proprio workflow e nessuno pubblica release. In un repository pubblico i
   pacchetti compilati non vengono caricati, perché chiunque abbia un account potrebbe scaricarli.
2. **Mac:** guarda il workflow `mac`. È la prima compilazione delle modifiche Swift.
3. **Unire a `main`:** il ramo Android, una volta unito, fa partire il workflow che aggiorna la beta pubblica.
4. **Server veri:** `CAIRN_ACCEPT_EULA=1`, solo per chi accetta l'[EULA](https://aka.ms/MinecraftEULA)
   (PC: `cargo test -p cairn-e2e --test real_servers -- --ignored`; Android: `bash emulator.sh`).

## Inventario dei problemi

Gravità: 1 dati, 2 sicurezza, 3 crash, 4 avvio, 5 build, 6 funzioni, 7 consumi, 8 interfaccia, 9 manutenzione.

| ID | Dove | Gr. | Problema e causa | Correzione | Test | Stato |
|---|---|---|---|---|---|---|
| W01 | `daemon/snapshots.rs` | 1 | Un ripristino fallito a metà lasciava file vecchi e nuovi mescolati: i file venivano sostituiti uno a uno, senza ritorno | File attuali messi da parte, registro su disco, annullamento anche al riavvio | 2 unitari | risolto |
| W02 | `daemon/snapshots.rs` | 1 | Con il backup automatico i dati vecchi non venivano mai liberati: `policy.json` era letto come indice rovinato e la pulizia si fermava | Si considerano solo i nomi degli indici | unitario | risolto |
| W03 | `daemon/data.rs`, `vault` | 1 | Nessun controllo dello spazio prima di copie e download | Controllo con 512 MB di riserva | 3 unitari | risolto |
| W04 | `store` | 1 | Database danneggiato: il motore non partiva | Copia dopo ogni modifica dell'elenco e prima delle migrazioni; il file rovinato resta | 3 unitari | risolto |
| W05 | installer | 4 | Con un server acceso `cairnd.exe` e `cairn-shim.exe` sono bloccati e l'aggiornamento non li sostituiva | Hook NSIS: motore fermato lasciando i server, programmi in uso rinominati | prova reale | risolto |
| W06 | `client` | 4 | Dopo un aggiornamento restava in uso il motore vecchio: si confrontava solo il protocollo | Confronto della versione e sostituzione | unitario e prova reale | risolto |
| W07 | `daemon/server.rs` | 1 | Uscendo con i server accesi, il motore non aspettava un ripristino in corso | Aspetta la fine delle copie | revisione | risolto |
| W08 | `shim`, `client` | 7 | `console.log` senza limite a server acceso, `daemon.log` mai ridotto | Divisione a 16 MB senza perdere righe; 2 MB per il motore | 2 unitari | risolto |
| W09 | `desktop` | 7 | Tutte le schermate e la mappa caricate all'avvio; richieste ogni 2-3 s anche a finestra nascosta; console piena ridisegnata a ogni riga | Caricamento su richiesta, pausa, righe con chiave stabile | 4 di interfaccia | risolto |
| W10 | `desktop` | 8 | Errori del motore in inglese | Traduzione dei più comuni | 3 di interfaccia | risolto |
| W11 | `desktop` | 1 | "Termina" chiudeva senza salvare al primo clic | Conferma | interfaccia | risolto |
| W12 | `desktop` | 3 | Un errore in una schermata lasciava vuota tutta la finestra | Protezione per schermata | interfaccia | risolto |
| W13 | `desktop` | 6 | Una risposta persa faceva credere fallito un lavoro ancora in corso | Tolleranza di 10 risposte | 2 di interfaccia | risolto |
| W14 | dipendenze | 2 | 7 avvisi RustSec: 1 su SQLite, 6 su `zip` (funzioni `extract` che Cairn non usa) | rusqlite 0.43, zip 9.10 | tutti, `cargo audit` | risolto |
| W15 | `daemon/servers.rs` | 6 | Se la cartella Java di Cairn spariva, il server non partiva più | Java viene riscaricato all'avvio | prova reale | risolto |
| W16 | `daemon/playit.rs` | 7 | L'intera console riletta ogni 3 s per cercare l'indirizzo | Si leggono solo le righe nuove | unitario | risolto |
| W17 | `java` | 7 | Le estrazioni interrotte restavano su disco | Rimosse all'avvio | unitario | risolto |
| W18 | `styles.css` | 8 | "Termina" ed "Elimina" non erano rossi, stato "Fermo" quasi invisibile | Stili in un livello, pallino vuoto | schermate | risolto |
| W19 | vari | 1 | Otto difetti trovati dalla revisione indipendente, quasi tutti nelle correzioni sopra: copia del database sovrascritta da uno vuoto, registro non scritto su disco, attesa del motore vecchio | Corretti | 2 unitari, prova reale | risolto |
| M01 | `Jobs.swift` | 6 | Un ripristino riuscito mostrava "il lavoro è finito senza risultato" | Risultato vuoto accettato | nessuno | da provare su Mac |
| M02 | `ServerView.swift` | 1 | "Termina" chiudeva senza conferma | Conferma | nessuno | da provare su Mac |
| M03 | `Daemon.swift` | 6 | Con il motore bloccato l'app aspettava fino a 15 minuti | 10 secondi per il saluto iniziale | nessuno | da provare su Mac |
| M04 | `ConsoleView.swift`, `Jobs.swift` | 8 | Console lunga caricata a pezzi, errori in inglese o in verde | Lettura fino in fondo, messaggi tradotti | nessuno | da provare su Mac |
| A01 | `Backups.kt` | 1 | Il ripristino cancellava il mondo prima di estrarre e leggeva tutto lo zip in memoria | Estrazione a parte, verifica, scambio annullabile | 5 unitari, 1 su emulatore | risolto |
| A02 | `Store.kt` | 1 | Una scrittura interrotta di `server.json` faceva sparire il server | Scrittura atomica | unitario | risolto |
| A03 | `Backups.kt` | 1 | Due backup nello stesso secondo diventavano uno | Nome sempre nuovo, uno alla volta | unitario | risolto |
| A04 | `Engine.kt` | 1 | Un server si poteva eliminare durante un backup o un ripristino | Rifiutato | revisione | risolto |
| A05 | `MainActivity.kt` | 6 | Schermata persa quando Android chiudeva l'app | Stato salvato | emulatore | risolto |
| A06 | `fetch-jre.py` | 5 | Java e playit "all'ultima versione": build diverse ogni giorno | `jre.lock.json`, Gradle wrapper | build | risolto |
| A07 | workflow, test | 2 | Server veri avviati, con EULA accettata, a ogni push | Solo su richiesta esplicita | emulatore | risolto |
| A08 | `MainActivity.kt` | 8 | Schede grigio-blu, "0 MB" | Colori di Cairn, dimensioni leggibili | schermate | risolto |
