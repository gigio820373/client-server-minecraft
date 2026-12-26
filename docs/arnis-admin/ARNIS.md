# Integrazione di Arnis

[Arnis](https://github.com/louis-e/arnis) 3.6.0 di Louis Erbkamm (louis-e) e collaboratori, Apache 2.0.

## Come si integra

Cairn scarica il programma dalle release ufficiali, ne controlla l'impronta e lo avvia come processo separato.

- **Perché non come libreria:** Arnis non pubblica una libreria. Includerlo aggiungerebbe al motore decine di dipendenze, alcune
  prese da Git, e circa 80 MB. Un suo errore fermerebbe anche il motore.
- **Perché non una sua API locale:** non esiste. La riga di comando ha già `--capabilities` e `--progress json`, pensati per
  essere usati da altri programmi.

## Matrice delle funzioni

Letta da `src/args.rs` della 3.6.0. "Esistente" era già in Cairn 0.6.1; "previsto" non è ancora scritto.

| Funzione | Opzione | Stato |
|---|---|---|
| Zona rettangolare | `--bbox` | esistente |
| Zona poligonale, anche più d'una e da GeoJSON | `--polygon`, `--polygon-file` | previsto |
| Punto di partenza | `--spawn-lat`, `--spawn-lng` | esistente |
| Terreno reale, piatto, solo terreno, blueprint | `--mode` | previsto |
| Scala, rilievo, livello del suolo, altezza massima | `--scale`, `--height-multiplier`, `--ground-level`, `--vanilla-height`, `--min-y`, `--max-y` | previsto |
| Rotazione e allineamento alle strade | `--rotation`, `--align-to-streets` | previsto |
| Allagamento | `--flood-level` | previsto |
| Riempimento, grotte, minerali | `--fillground`, `--caves`, `--cave-style`, `--cave-biomes`, `--cave-ores`, `--cave-seed` | previsto |
| Edifici, interni, facciate, dati aggiuntivi | `--no-buildings`, `--interior`, `--building-facades`, `--overture` | previsto |
| Facciate da fotografie | `--mapillary-facades` | previsto, con token dell'utente |
| Strade, insegne, oggetti 3D | `--road-detail`, `--lowered-streets`, `--signage`, `--props` | previsto |
| Alberi, campi, copertura reale | `--max-tree-size`, `--fields`, `--canopy-height`, `--tree-realm` | previsto |
| LiDAR e misure | `--lidar`, `--garden-detail`, `--measured-*`, `--lidar-max-mb` | previsto |
| Inverno, post-apocalittico, Natale | `--winter`, `--post-apocalyptic`, `--christmas` | previsto |
| Veicoli, pedoni, semafori, inseguimenti | `--moving-vehicles`, `--pedestrians`, `--traffic-lights`, `--police-chase` | previsto |
| Eventi | `--zombie-outbreak`, `--disasters`, `--discoveries` | previsto |
| Luna e Marte | `--body`, `--body-gravity` | previsto |
| One World, a celle | `--one-world`, `--world-name`, `--origin` | previsto |
| Live One World | `--live`, `--live-version`, `--live-port` | previsto, solo Vanilla |
| Dati OSM locali | `--file`, `--save-json-file`, `--osm-pbf` | previsto |
| Anteprima dall'alto del mondo creato | `--map-preview` | previsto |
| Anteprima di grotte e clima, senza generare | `--cave-zone-map`, `--climate-map` | previsto |
| LOD per Distant Horizons e Voxy | `--dh-lod`, `--voxy-lod` | previsto |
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
