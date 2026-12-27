# CairnAdmin: plugin e protocollo

`plugin/` contiene il plugin (Java 21, API Paper 1.21.4). Il motore ne include una copia, `plugin/packaged/CairnAdmin.jar`.

```sh
cd plugin
./gradlew build stub publishToEngine                          # test, JAR, copia per il motore
cd .. && cargo test -p cairn-e2e --test admin_link -- --ignored   # motore vero contro protocollo vero, senza Minecraft
```

Gli stessi sorgenti danno lo stesso JAR, byte per byte. Dopo una modifica va salvato anche `plugin/packaged/CairnAdmin.jar`.

## Server

| Server | Stato |
|---|---|
| Paper 1.21.4, 1.21.11 e 26.3 | **provati con server veri** (27 dicembre 2026, `real_admin`) |
| Purpur 1.21.11 | **provato con un server vero** |
| Altre versioni di Paper e Purpur da 1.21.4 | previste, non provate |
| Spigot | non dichiarato: mancano alcune API di Paper |
| Folia | rifiutato: divide il mondo fra più thread |
| Vanilla, Fabric, Quilt, Forge, NeoForge | nessun plugin: restano console e protocollo di gestione di Minecraft |

## Collegamento

1. Cairn installa il JAR, a server fermo e dopo un backup, solo quando l'utente lo chiede.
2. Cairn scrive `plugins/CairnAdmin/link.json` con una chiave casuale di 256 bit e i permessi. A ogni avvio la chiave cambia.
3. Il plugin guarda il file ogni secondo. Se c'è, ascolta su `127.0.0.1`, su una porta libera che scrive in `port`.
4. Se il file cambia o sparisce, tutti i collegamenti si chiudono e i lavori in corso si fermano: è la revoca.

Da un altro dispositivo si passa dal collegamento cifrato di Cairn con il telefono. Il plugin non ascolta mai sulla rete.

## Messaggi

Ogni messaggio è lungo quattro byte di lunghezza (big endian) più un oggetto JSON in UTF-8. Al massimo 1 MB per richiesta, 4 MB per risposta.

Le prove sono HMAC-SHA256, con la chiave, di `cairn-admin:<lato>:<primo>:<secondo>`, in esadecimale.

```text
plugin -> {"hello":"cairn-admin","protocols":[1],"nonce":P}
Cairn  -> {"protocol":1,"client":"Cairn 0.8.0","nonce":C,"proof":HMAC("client",P,C)}
plugin -> {"ok":true,"proof":HMAC("server",C,P),"capabilities":[...],"permissions":[...],"minecraft":...}

Cairn  -> {"id":"a-1","op":"world.set","args":{"world":"world","time":6000},"timeoutMs":10000}
plugin -> {"id":"a-1","event":"progress","done":10,"total":100}      solo per i lavori lunghi
plugin -> {"id":"a-1","ok":true,"result":...}
plugin -> {"id":"a-1","ok":false,"error":{"code":"FORBIDDEN","message":"..."}}
```

`cancel` con `{"id":"a-1"}` ferma un lavoro. Una modifica ripetuta con lo stesso `id` riceve la risposta già data e non si ripete.

| Codice | Significato |
|---|---|
| `BAD_REQUEST`, `UNKNOWN_OPERATION` | richiesta scritta male o sconosciuta |
| `FORBIDDEN` | chiave sbagliata, revocata, o permesso mancante |
| `TOO_LARGE`, `TOO_MANY`, `DUPLICATE` | limiti: 16 richieste insieme, 100 al secondo, 4 client |
| `NOT_FOUND`, `NOT_SUPPORTED`, `CONFLICT` | non c'è, non esiste in questa versione, il server non ha accettato |
| `TIMEOUT` | il server era troppo occupato e **non** ha fatto niente |
| `PARTIAL` | si è fermato dopo aver cambiato qualcosa: il messaggio dice quanto e come disfarlo |
| `CANCELLED`, `INTERNAL` | annullato; errore del plugin |

Una versione nuova aggiunge operazioni, che si scoprono da `capabilities`, senza cambiare numero. Il numero cambia solo se cambia ciò
che c'è già.

## Permessi

| Permesso | Operazioni | Di solito |
|---|---|---|
| `server.read` | `server.status` | sì |
| `worlds.read` | `worlds.list`, `world.rules` | sì |
| `players.read` | `players.list`, `access.list` | sì |
| `blocks.read` | `blocks.read`, `blocks.preview`, `edits.list` | sì |
| `entities.read` | `entities.list` | sì |
| `settings.write` | `settings.set` | sì |
| `worlds.write` | `world.set`, `world.rule`, `world.save`, `world.load`, `world.unload` | sì |
| `players.write` | `player.teleport`, `player.gamemode`, `player.kick`, `access.set` | sì |
| `blocks.write` | `blocks.upload`, `blocks.apply`, `blocks.undo` | sì |
| `entities.write` | `entities.remove` | no |
| `inventories.read`, `inventories.write` | `player.inventory`, `inventory.set` | no |

Il controllo è nel plugin. Il registro `audit.log` dice chi, quando, cosa e con quale esito, mai la chiave.

## Modifiche ai blocchi

- Al massimo 500.000 blocchi per volta, 2.000 per tick e circa 5 ms per tick, un chunk alla volta. Un solo lavoro per volta.
- Lo stato di prima è sul disco **prima** che il blocco cambi: si può disfare anche dopo un crash. Restano le ultime 20 modifiche.
- Disfacendo, un blocco che qualcuno ha cambiato nel frattempo resta com'è, e la modifica resta nell'elenco: due modifiche una sopra
  l'altra si possono disfare in qualsiasi ordine. Le casse messe dalla modifica si tolgono solo se vuote.
- Ogni modifica ricorda l'identificativo del mondo, non solo il nome: su un altro mondo non si può disfare.
- Casse, cartelli e simili si saltano, se non lo si chiede apposta: il loro contenuto non si potrebbe ripristinare.
- Non si crea terreno nuovo, e i file del mondo non si toccano mai direttamente.
- Strutture: `.schem` (Sponge 2 e 3), `.nbt`, o una zona di un mondo dell'archivio, anche fatto da Arnis. Le entità e il contenuto dei
  contenitori delle strutture non si copiano.
