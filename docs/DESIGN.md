# Cairn: design di riferimento

Nome provvisorio (marchi e omonimie non verificati). Server manager Minecraft locale per
Windows x64/ARM64 e macOS Apple Silicon.

## Principi
- Demone headless Rust/Tokio; GUI Tauri v2 sostituibile; nessun Docker, nessun browser esterno.
- Nessuna porta TCP aperta di default: named pipe (Windows) o Unix socket (macOS) per l'utente corrente.
- Nessuna azione su rete, firewall o EULA senza consenso esplicito.

## Processi
    GUI / CLI ── JSON-RPC 2.0 (WebSocket framing) ── cairnd ── SQLite, vault
                                                       │ una riga JSON per richiesta
                                                  cairn-shim (uno per istanza) ── server

Lo shim possiede il processo, stdin/stdout e il Job Object (o process group): il demone può
crashare o aggiornarsi e riagganciarsi. `stop_with_daemon` vale solo per l'arresto ordinato.

## Fatti da non dimenticare
- Il Java richiesto si legge da `javaVersion.majorVersion` del JSON di versione (26.1+ chiede Java 25).
- Fabric prima di 26.1 usa nomi intermediary: per trovare classi client serve un indice per versione.
- NTFS non ha Copy-on-Write e limita a 1023 i link per file. Hardlink solo per JAR immutabili.
- Snapshot: istantanei su APFS/ReFS, incrementali su NTFS. A server acceso: `save-off`,
  `save-all flush`, copia, `save-on`.
- Su Windows i selettori NIO di Java 16+ usano un socket AF_UNIX nella cartella temporanea: sotto
  `AppData` può fallire e il server non parte. Le JVM ricevono un `jdk.net.unixdomain.tmpdir` inesistente.
- Minecraft può uscire con codice 0 dopo un crash: lo shim cerca marcatori nelle righe di errore.
- RCON ascolta sull'IP del server: disattivato di default.
- Waterfall non è mantenuto; Folia richiede `folia-supported: true`; Spigot si compila con BuildTools.

## Interfaccia
- **Visual Stack Composer:** binario verticale a slot (Core → Versione → Loader → Modpack → Rete →
  Crossplay → Backup). Compatibilità calcolata solo dal demone (`compose.validate`), con dry run
  prima di costruire. Vista Proxy per collegare istanze a Velocity.
- **Diagnostic Stream:** regole TOML aggiornabili (versione Java, invalid dist, Mixin, classi
  mancanti, OOM, porta occupata) con azioni rapide; snapshot prima di ogni azione distruttiva.
- **LAN Companion:** opt-in, TLS, pairing PIN/QR, token revocabili, solo stato/log/start/stop.

## Modpack Sanitizer
Staging sicuro → download verificato → ispezione → classificazione → dipendenze → revisione → commit.

Fonti: `.mrpack`, CurseForge `manifest.json` (chiave nel Keychain/Credential Manager, download
manuale se non distribuibile), Prism/MultiMC, ATLauncher, server pack (script mai eseguiti).

Precedenza: scelta utente → regola curata → metadati espliciti del loader di destinazione →
bytecode + indicazione della piattaforma. Automatica solo con confidenza alta, altrimenti si chiede.
`"*"`/`both` non bastano; `Dist.CLIENT` protetto non è una prova; senza metadati non si esclude mai.
Una libreria richiesta da una mod tenuta torna in revisione. La quarantena è reversibile.

Difese sugli archivi: zip-slip, path assoluti, symlink, nomi riservati Windows, collisioni di
maiuscole, limiti anti zip bomb.

Stato in M5: i backup sono incrementali per contenuto (indice JSON e blob SHA-256 in
`snapshots/<id>`), senza link; le metriche restano in memoria; niente ancora in SQLite.

Stato in M4: le scelte dell'utente stanno in `sanitizer.json`, lo stato per istanza in
`.cairn/mods.json` (non ancora in SQLite). La chiave CurseForge è in un file privato nella cartella
dati, non ancora nel Keychain/Credential Manager. Un pack non può scrivere jar fuori da `mods/`,
script, `libraries/`, `eula.txt`; le chiavi di rete e RCON di `server.properties` le decide Cairn.

## Java isolato
Temurin, poi Zulu (copre Java 8 su macOS arm64). SHA-256, estrazione sicura, prova con `java -version`,
rename atomico. Mai toccare `JAVA_HOME`; rimuovere `JAVA_TOOL_OPTIONS` e affini. Su Windows ARM64,
x64 emulato solo con consenso. Memoria: riserva max(4 GB, 25%), +5 GB col client aperto.
G1 di default; ZGC da 10 GB di heap (`-XX:+ZGenerational` solo su Java 21–22).

## Schema dati
Le migrazioni stanno in `crates/store/migrations`, una per milestone. Previste: `java_runtime`,
`port_binding`, `proxy_link`, `blob`, `instance_file` (stato active/quarantined/disabled con
evidenze), `mod_decl`, `sanitizer_rule`, `snapshot`, `backup_policy`, `metric`, `incident`.

## Protezioni (M5)
`guard.rs` legge `server.properties` come Java (vince l'ultima riga) prima di ogni esposizione:
con `online-mode=false` solo loopback. Le modifiche esterne si rilevano confrontando i valori di
Cairn, non l'hash del file, perché Minecraft lo riscrive a ogni avvio. Override Pin/Range: vedi Auto-Tuner.

## Auto-Tuner (M6, primo blocco)
`crates/adaptive-tuner` è puro e deterministico. Precedenza: scelta dell'utente, limiti di
sicurezza, piano. Stato in `tuning.json` accanto all'istanza (nessun file = manuale); `written`
ricorda i valori scritti, per distinguere le modifiche a mano. Modalità Ibrida non serve: Automatico
con valori bloccati la copre. Il Governor (Paper) legge `tick query` ogni 30 s, più lento dei 2–5 s della specifica per non
riempire la console; il plugin è compilato contro firme scritte a mano (`bridge/stubs`), perché serve
solo al momento della compilazione. Mancano: mobcaps e bot nel Governor, file YAML, ottimizzazioni di
sistema, profilo del disco, telemetria tra sessioni.

## Milestone
1. **Fondamenta:** workspace, demone, shim, PlatformAdapter, IPC, SQLite, CLI, CI.
2. **Primo server:** vault, download verificati, Java gestito, Vanilla e Paper.
3. **GUI:** Tauri, Composer, console, tray.
4. **Modded:** Fabric, Quilt, Forge, NeoForge, import, Sanitizer.
5. **Dati:** snapshot, Diagnostic Stream, metriche, backup.
6. **Rete e rilascio:** proxy, Geyser, mDNS, firewall, Companion, firma e notarization.

Rilascio macOS: Developer ID su tutti i binari, hardened runtime, `notarytool`, `stapler`
(ad-hoc in sviluppo). Windows: Authenticode.
