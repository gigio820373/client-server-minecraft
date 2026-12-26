# Auto-Tuner su Windows

Scheda **Prestazioni** di un server.

## Cosa legge
Core fisici e thread, core veloci e a basso consumo (quando Windows li distingue), RAM totale e libera,
CPU in uso, disco (tipo e spazio), versione di Java, batteria o corrente, TPS/tick dal server.
La temperatura non viene letta.

## Cosa modifica
- Memoria di Java (`-Xmx`/`-Xms`) e i parametri G1.
- `view-distance` in `server.properties`.
- `simulation-distance` solo se togli **Preserva vanilla** o la blocchi tu.

Non tocca mondi, giocatori, backup, plugin, `bukkit.yml`, `spigot.yml` o i file di Paper, e non cambia i
worker dei chunk: restano quelli predefiniti del server.

## Quando
Tutto vale al **prossimo avvio**. A server acceso, solo con **Controllo mentre il server è acceso**:
distanze (Paper/Purpur 1.20.3+, plugin CairnBridge), pausa di Chunky, rinvio dei backup (al massimo 10 minuti).

## Tornare indietro
**Ripristina configurazione precedente** rimette `server.properties` e memoria com'erano prima
dell'ultimo **Applica modifiche**, e spegne l'applicazione automatica.

## Misurare
**Esegui benchmark** osserva il server per 1 o 5 minuti: TPS, tick medio e P95, CPU, RAM, pause di Java.
Non crea carico: fai tu la prova (farm, redstone…), applica, e ripetila.

## Ancora da verificare su hardware vero
Nessun miglioramento di prestazioni è stato misurato. Non provati: CPU ibride, Xeon con molti thread,
portatili a batteria, Windows ARM64 (la build prodotta qui è x86-64). Folia non ha il controllo dal vivo.
