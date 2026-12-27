# Integrazione di Arnis

[Arnis](https://github.com/louis-e/arnis) 3.6.0 di Louis Erbkamm (louis-e) e collaboratori, Apache 2.0.

## Come si integra

Cairn scarica il programma dalle release ufficiali, sempre nella versione 3.6.0, ne controlla l'impronta e lo avvia come processo separato.

- **Perché non come libreria:** Arnis non pubblica una libreria. Includerlo aggiungerebbe al motore decine di dipendenze, alcune
  prese da Git, e circa 80 MB. Un suo errore fermerebbe anche il motore.
- **Perché non una sua API locale:** non esiste. La riga di comando ha già `--capabilities` e `--progress json`, pensati per
  essere usati da altri programmi.

## Matrice delle funzioni

Letta da `src/args.rs` della 3.6.0. "Esistente" era già in Cairn 0.6.1; "fatto" è nell'app e accettato dal programma vero; "previsto" non è ancora scritto.

| Funzione | Opzione | Stato |
|---|---|---|
| Zona rettangolare | `--bbox` | esistente |
| Zona poligonale, anche più d'una e da GeoJSON | `--polygon`, `--polygon-file` | fatto |
| Punto di partenza | `--spawn-lat`, `--spawn-lng` | esistente |
| Terreno reale, piatto, solo terreno, blueprint | `--mode` | fatto |
| Scala, rilievo, livello del suolo, altezza massima | `--scale`, `--height-multiplier`, `--ground-level`, `--vanilla-height`, `--min-y`, `--max-y` | fatto |
| Rotazione e allineamento alle strade | `--rotation`, `--align-to-streets` | fatto |
| Allagamento | `--flood-level` | fatto |
| Riempimento, grotte, minerali | `--fillground`, `--caves`, `--cave-style`, `--cave-biomes`, `--cave-ores`, `--cave-seed` | fatto |
| Edifici, interni, facciate, dati aggiuntivi | `--no-buildings`, `--interior`, `--building-facades`, `--overture` | fatto |
| Facciate da fotografie | `--mapillary-facades` | fatto, con token dell'utente; mai provato con dati veri |
| Strade, insegne, oggetti 3D | `--road-detail`, `--lowered-streets`, `--signage`, `--props` | fatto |
| Alberi, campi, copertura reale | `--max-tree-size`, `--fields`, `--canopy-height`, `--tree-realm` | fatto |
| LiDAR e misure | `--lidar`, `--garden-detail`, `--measured-*`, `--lidar-max-mb` | fatto |
| Inverno, post-apocalittico, Natale | `--winter`, `--post-apocalyptic`, `--christmas` | fatto |
| Veicoli, pedoni, semafori, inseguimenti | `--moving-vehicles`, `--pedestrians`, `--traffic-lights`, `--police-chase` | fatto |
| Eventi | `--zombie-outbreak`, `--disasters`, `--discoveries` | fatto |
| Luna e Marte | `--body`, `--body-gravity` | fatto |
| One World, a celle | `--one-world`, `--world-name`, `--origin` | fatto |
| Live One World | `--live`, `--live-version`, `--live-port`, `--live-lan` | scritto, mai avviato con Minecraft; solo Vanilla |
| Dati OSM locali | `--file`, `--save-json-file`, `--osm-pbf` | previsto |
| Anteprima dall'alto del mondo creato | `--map-preview` | fatto |
| Anteprima di grotte e clima, senza generare | `--cave-zone-map`, `--climate-map` | previsto |
| LOD per Distant Horizons e Voxy | `--dh-lod`, `--voxy-lod` | fatto |
| Bedrock | `--bedrock` | da valutare: solo se il file si apre davvero |
| Luanti e Hytale | `--luanti`, `--hytale` | escluso: Cairn gestisce Minecraft |
| Leaf B_Linear | `--region-format` | escluso: Cairn non offre Leaf |
| Strumenti per sviluppatori | `--bake-model-catalogue` e simili | escluso |

## Licenze dei dati

La licenza Apache 2.0 copre il codice, non i dati.

| Dato | Fonte | Condizioni |
|---|---|---|
| Mappa | OpenStreetMap | ODbL, attribuzione visibile |
| Edifici aggiuntivi | Overture Maps | attribuzione, come indicato in Arnis |
| Dettagli degli edifici | progetto Arnis | [condizioni proprie](https://tiles.arnisproject.com/entries/v1/TERMS.txt): vietato usarli per un prodotto o servizio commerciale |
| Altitudine | Mapterhorn, Copernicus | attribuzione |
| Copertura del suolo | ESA WorldCover | attribuzione |
| LiDAR e foto aeree | enti pubblici, diversi per zona | attribuzione della singola fonte |
| Facciate | Mapillary | token e condizioni dell'utente |

L'elenco completo è in "License and Credits" di Arnis (`src/gui/js/license.js`).

- **Immagini della mappa** (`tile.openstreetmap.org`): attribuzione, cache, vietato scaricarle in massa o in anticipo.
- **Ricerca** (Nominatim): al massimo una richiesta al secondo, vietato il completamento automatico.

## Prove

| Prova | Comando | Esito |
|---|---|---|
| Ogni opzione e ogni valore accettati dal programma | `ARNIS=<programma> cargo test -p cairn-daemon real_arnis -- --ignored` | 114 su 114 |
| Triangolo nel server, progetto che cresce, sovrapposizione rifiutata e poi autorizzata, annullamento | `cargo test -p cairn-e2e --test real_maps -- --ignored` | superata |

Nessuno di questi mondi è ancora stato aperto da un server Minecraft: serve l'EULA. Facciate da fotografie (token Mapillary), LiDAR e
progetti a celle sopra 4 km² non sono provati con dati veri.

## Live One World

È un server come gli altri nell'elenco di Cairn, ma lo avvia Arnis. Si crea solo accettando l'EULA nell'app. Il suo mondo compare in
"I miei mondi" e, a server spento, si può ampliare, togliere o esportare.

Arnis salva solo quando riceve Ctrl+C: il supervisore gli manda quel segnale e aspetta fino a tre minuti prima di chiuderlo. Mentre è
acceso non si fanno backup, perché il terreno cambia di continuo. Arnis usa RCON al suo interno, solo su questo computer.

## Progetti One World

Ogni nuova zona si costruisce su una copia. Prima di sostituire il mondo, Cairn confronta i chunk: se uno già esistente
cambierebbe, si ferma e chiede il consenso.
