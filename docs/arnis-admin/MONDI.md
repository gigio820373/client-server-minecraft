# I miei mondi

Un mondo sta sempre in un posto solo: nella cartella di un server, oppure nell'archivio, `worlds/<id>` nella cartella dati. L'elenco è
nel database (tabella `world`); i mondi creati dai server si aggiungono da soli.

| Azione | Cosa succede |
|---|---|
| Importa | copia da cartella o `.zip`, controllata prima di comparire. L'originale non si tocca |
| Usa in un server | backup, poi il mondo entra nel server; quello che c'era passa nell'archivio |
| Togli dal server | backup, poi passa nell'archivio. Il server ne crea uno nuovo al prossimo avvio |
| Ricomincia | come sopra, con il seed scelto |
| Da un backup | mondo nuovo nell'archivio. Il server resta com'è |
| Esporta | `.zip` nei Download con `cairn-world.json` (nome, versione, seed) |
| Cestino | solo per i mondi dell'archivio. L'eliminazione definitiva chiede di scrivere il nome |

Con il server acceso si può solo guardare: ogni altra azione viene rifiutata.

## Protezioni

- Archivi: percorsi pericolosi, collegamenti, nomi doppi, dimensioni false o anomale vengono rifiutati prima di scrivere.
- Un mondo più nuovo del server non si può usare. Se la versione non si riconosce, Cairn chiede conferma.
- Un lavoro interrotto non lascia un mondo a metà: la cartella provvisoria sparisce al prossimo avvio.
- Ogni spostamento è annotato su disco prima di cominciare (`worlds/moving-<id>`). Dopo un crash Cairn lo completa o lo annulla prima
  di far partire il server; un mondo che il database non conosce ricompare nell'elenco.
- Quando una zona nuova sostituisce terreno già esistente, la versione di prima finisce nel cestino.
- Bedrock: riconosciuto e rifiutato con una spiegazione. Un server Java non lo può aprire.

## Dove stanno le parti

| Versione | Nether e End |
|---|---|
| Vanilla e mod, prima di 26.1 | `world/DIM-1`, `world/DIM1` |
| Paper e simili, prima di 26.1 | `world_nether/DIM-1`, `world_the_end/DIM1`, accanto al mondo |
| Tutti, da 26.1 | `world/dimensions/minecraft/...` |

Cairn sposta insieme le tre cartelle. Verso Vanilla rimette le dimensioni al loro posto; verso Paper lo fa Paper al primo avvio.

I mondi dell'archivio non hanno backup pianificati: non cambiano finché non entrano in un server, che ha i suoi.
