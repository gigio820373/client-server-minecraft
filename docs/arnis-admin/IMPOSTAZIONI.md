# Impostazioni e accessi

## `server.properties`

Il catalogo è in `crates/daemon/src/properties.rs`: chiave, tipo, valori ammessi, predefinito, versioni in cui esiste.
Fonte: [Minecraft Wiki](https://minecraft.wiki/w/Server.properties), letta il 27 dicembre 2026.

Ogni proprietà ha tre valori distinti:

| Valore | Da dove viene |
|---|---|
| attivo | il server, se risponde; altrimenti ciò che ha letto all'avvio più i cambi confermati |
| salvato | il file |
| in attesa | Cairn, che lo scrive subito prima del prossimo avvio |

A server acceso il gioco riscrive il file per intero: per questo una modifica che vuole il riavvio non va scritta subito.

| Come si cambia in diretta | Quando | Proprietà |
|---|---|---|
| Protocollo di gestione di Minecraft | da 1.21.9, se attivi "Modifiche in diretta" | circa 20: messaggio, giocatori massimi, distanze, volo, protezione dello spawn e altre |
| Console | sempre | difficoltà, modalità di gioco, whitelist |
| Mai | - | tutte le altre: aspettano il riavvio |

Una modifica in diretta è data per riuscita solo quando il server la conferma. Il protocollo ascolta solo su `127.0.0.1`, su una
porta e con una chiave nuove a ogni avvio. **Non ancora provato con un server vero**: serve l'EULA.

Commenti, ordine e chiavi sconosciute restano. Porta, indirizzo, RCON e mondo si cambiano solo dalle loro schermate.

## Accessi

`access.check` dice chi può entrare davvero. Tre cose diverse: l'**autenticazione** (`online-mode`: è davvero lui?), la **whitelist**
(può entrare?) e i **permessi** (cosa può fare dentro?).

- Un server che crede a un proxy senza firma (`bungeecord: true`, o Velocity senza chiave) è trattato come non autenticato:
  Cairn rifiuta di aprirlo alla rete.
- Cambiare `online-mode` vuole il server fermo, una conferma e un backup.

### Da offline a online

Con `online-mode=false` l'identificativo di un giocatore dipende dal nome, con `true` dal suo account. Dopo il cambio il gioco non
trova più inventario, progressi e statistiche: i file restano, sotto il vecchio identificativo, in `playerdata`, `advancements` e
`stats` del mondo (da 26.1 in `players/`). Cairn non li converte da solo, perché dal nome non si può sapere con certezza di chi erano.
Il backup fatto prima del cambio permette di tornare indietro.
