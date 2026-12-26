# Auto-Tuner

Questo documento riguarda l'app **Android**. Windows e Mac hanno ancora l'Auto-Tuner precedente
(motore Rust, `crates/adaptive-tuner`): la logica Android è in Kotlin (`AutoTune.kt`, `Configs.kt`,
`Benchmark.kt`) perché l'app non usa il motore del computer.

## Dove si trova
Apri un server, scheda **Prestazioni**.

## Cosa rileva
Architettura, thread, core veloci e a risparmio (se Android li dice), memoria totale e libera, spazio,
temperatura, risparmio energetico, limiti in background. I core fisici e il tipo di memoria interna
non sono rilevabili: l'app lo scrive.

## Cosa modifica
| File | Chiavi | Quando |
|---|---|---|
| impostazioni del server | memoria di Java | sempre, entro un tetto per dispositivo |
| server.properties | view-distance, sync-chunk-writes, network-compression-threshold | sempre |
| server.properties | simulation-distance, pause-when-empty-seconds | con "Preserva vanilla" spento, o se scelte a mano |
| config/paper-global.yml | chunk-system.worker-threads | Paper/Purpur, modalità Prestazioni o Risparmio, se il file c'è già |
| bukkit.yml, spigot.yml | limiti di mob, raggio di attivazione, unione oggetti | Paper/Purpur con "Preserva vanilla" spento, su dispositivi piccoli o in Risparmio |

**Tutte le modifiche ai file richiedono un riavvio** e si applicano solo a server spento.

## Mentre il server è acceso
Con "Regola da solo" (spento di partenza): con 6 misure (una ogni 15 s) e almeno 2 minuti fra due
interventi, su Paper/Purpur abbassa e rialza le distanze senza superare quelle di partenza; con
"Preserva vanilla" tocca solo la distanza visiva. Mette in pausa Chunky e rimanda i backup automatici
(al massimo 10 minuti). Non ferma il server.

## Ripristino
**Ripristina configurazione precedente** rimette i file com'erano prima dell'ultimo "Applica". Le copie
stanno in `autotune/prima` nella cartella del server. Mondi e giocatori non vengono toccati.

## Misurare il miglioramento
1. Prepara una situazione (per esempio entra e raggiungi la farm) ed esegui il benchmark.
2. Spegni, premi Ottimizza e Applica, riaccendi.
3. Rifai la stessa situazione ed esegui di nuovo: le due misure compaiono una sotto l'altra.

Il benchmark non aggiunge carico e non crea mondi di prova.

## Limiti e cosa resta da verificare
- Nessun profilo è stato misurato su un telefono o tablet vero: le soglie e i valori sono punti di partenza.
- Non è dimostrato che le prestazioni migliorino: va misurato con il benchmark.
- Non ci sono prove di carico automatiche (farm, villager, redstone) su mondi temporanei.
- Entità e chunk attivi non vengono contati.
- Folia: nessuna regolazione dal vivo.
