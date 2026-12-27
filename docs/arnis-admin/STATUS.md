# Arnis, mondi e amministrazione live: stato del lavoro

Ramo `private/windows-arnis-admin`, nato da `private/windows-client-improvements` (`7de0422`, 0.6.1). Versione prevista: 0.8.0,
perché 0.7.0 è già usata da `feature/autotuner-*`, che non è in questa base.

I rami sono sul repository originale, pubblico, per scelta dell'utente (27 dicembre 2026). `main` non è stato toccato.

## Fasi

| Fase | Stato |
|---|---|
| 1. Base, inventario, matrice Arnis | fatto |
| 2. Archivio dei mondi | motore fatto e provato con il server finto; interfaccia nella fase 6 |
| 3. Generatore Arnis | motore fatto e provato con Arnis vero, tranne Live One World; interfaccia nella fase 6 |
| 4. `server.properties` e accessi | motore fatto e provato con il server finto; interfaccia nella fase 6 |
| 5. Plugin `CairnAdmin` e protocollo | fatto e provato senza Minecraft; interfaccia nella fase 6 |
| 6. Interfaccia | fatta e vista nell'app vera, a 1200x800 e 920x620 |
| 7. Revisione, prove e build Windows | fatto, con server Minecraft veri |
| 8. macOS | compilato e provato su GitHub (macOS 26), mai aperto a mano: `docs/arnis-admin/MACOS.md` sul suo ramo |
| 8. Android | fatto e provato sull'emulatore: `docs/arnis-admin/ANDROID.md` sul suo ramo |

## Inventario di partenza

Gravità: 1 dati, 2 sicurezza, 6 funzioni, 9 manutenzione.

| ID | Dove | Gr. | Situazione | Soluzione | Stato |
|---|---|---|---|---|---|
| N01 | `daemon/arnis.rs` | 9 | Si scarica sempre l'ultima versione di Arnis: opzioni e avanzamento possono cambiare senza preavviso | Versione fissata e provata, `--capabilities` | risolto |
| N02 | `daemon/arnis.rs` | 6 | Si usano 6 opzioni; l'avanzamento si legge dal testo | Tutte le opzioni della matrice, `--progress json` | risolto |
| N03 | `daemon/arnis.rs` | 6 | Il mondo sostituito resta nella cartella del server con un altro nome, invisibile dall'app | Passa nell'archivio dei mondi | risolto |
| N04 | `daemon/arnis.rs` | 1 | Si spostano solo `world`, `_nether` e `_the_end` | Regole di disposizione comuni, anche per 26.1 e successive | risolto |
| N05 | motore | 6 | Nessun elenco dei mondi, importazione, esportazione o cestino | Fase 2 | risolto |
| N06 | `daemon/snapshots.rs` | 6 | Un backup si ripristina solo sopra il server e non si può verificare da solo | Verifica e ripristino in un mondo nuovo | risolto |
| N07 | `daemon/files.rs` | 6 | `server.properties` è solo testo, a server fermo | Catalogo tipizzato con valore attivo, salvato, in attesa | risolto |
| N08 | `daemon/guard.rs` | 2 | Si controlla `online-mode`, non proxy e forwarding | Controllo di `paper-global.yml` e `spigot.yml` | risolto |
| N09 | `daemon/bridge` | 6 | Il plugin riceve ordini dalla console e non risponde | Plugin `CairnAdmin` con protocollo proprio | risolto |
| N10 | `daemon/jobs.rs` | 6 | Un lavoro si vede solo nella schermata che l'ha avviato | Elenco dei lavori | risolto |
| N11 | `desktop/MapWorld.tsx` | 9 | L'indirizzo delle mappe è fisso nel codice; OpenStreetMap chiede di poterlo cambiare senza aggiornare l'app | Fornitore configurabile | risolto |
| N12 | `desktop/MapWorld.tsx` | 6 | Ricerca senza cache e senza limite di frequenza | Una richiesta al secondo, risultati conservati | risolto |

## Prove

| Cosa | Esito | Con che cosa |
|---|---|---|
| Motore | superati | server finto |
| Arnis: 114 opzioni, mondi, progetti, annullamento | superati | Arnis 3.6.0 vero, dati veri |
| Plugin: protocollo e modifiche ai blocchi | superati | terreno in memoria |
| Motore e plugin insieme | superati | protocollo vero, senza Minecraft |
| Interfaccia | superati | test, e app vera con server e plugin finti; la versione finale è stata aperta con il suo motore |
| Mappe chieste dal telefono | superati | test automatico, e app Android nell'emulatore con motore e Arnis veri |
| Server Minecraft veri: avvio e arresto | superati | Vanilla e Paper, 1.21.11 e 26.3 |
| Plugin su server veri, in un mondo di Arnis: mondo, regole, impostazioni, blocchi, casse, creature, whitelist, riavvio | superati | Paper 1.21.4, 1.21.11, 26.3; Purpur 1.21.11 |
| Impostazioni in diretta con il protocollo di Minecraft | superati | Vanilla 1.21.11 e 26.3 |
| Live One World: primo avvio, arresto, ripresa | superati | Arnis 3.6.0 e Minecraft 26.3 veri |
| Con giocatori collegati: inventari, teletrasporto, espulsione, blocchi cambiati da altri | **mai provato** | servono account veri |

## Revisioni indipendenti

Due revisioni del 27 dicembre 2026, su motore e su plugin e interfaccia: 24 punti. Corretti 23, con prove per quelli sui dati.

- **Dati:** copia di un mondo senza blocco del server; mondo perso dall'elenco dopo un crash; recupero che poteva cancellare l'originale;
  Nether nuovo tornando a Paper; sostituzione di terreno senza copia; annullamento applicabile a un altro mondo o dimenticato a metà.
- **Sicurezza:** server offline raggiungibile con playit; `bungeecord: yes` non riconosciuto; `level.dat` costruito per bloccare il motore;
  connessioni estranee che tenevano fuori Cairn.
- **Interfaccia:** consensi che restavano validi per una richiesta diversa; zona salvata sopra un'altra.
- **Terza revisione, sul Mac:** nessun errore di compilazione certo, 12 difetti d'uso corretti. Uno c'era anche su Windows (il consenso
  per una mappa molto grande restava valido per un'altra zona) ed è corretto.
- **Non era un difetto:** l'ampliamento di progetti aperti da 26.1. Arnis riconosce la nuova disposizione (letto nel suo codice).

## Mappe dal telefono

Il collegamento cifrato di `link.rs` accetta anche `places`, `profiles`, `map`, `jobs` e `cancel`; i dati in più stanno nel campo `m`.
La risposta a `list` contiene `maps: true`: chi non lo trova non mostra le mappe, e le app vecchie lo ignorano. Un telefono può solo
**aggiungere** un mondo all'archivio del computer (lato fino a 5 km) e annullare quel tipo di lavoro. Il resto risponde "comando non permesso".

`CAIRN_LINK_PORT` serve alle prove: cambia porta e ascolta solo su questo computer.

L'elenco delle impostazioni per Android è scritto dai test del motore:
`CAIRN_WRITE_LIST=1 cargo test -p cairn-daemon android`. Senza la variabile lo stesso test controlla che sia aggiornato.

## Trovato solo con i server veri

- **Live One World non partiva** con alcune opzioni avanzate: Arnis dal vivo costruisce solo con i valori normali. Ora Cairn lo dice prima,
  e la prova `real_arnis_live` confronta l'elenco con il programma.
- **Arnis cambiava il Minecraft dell'utente:** dal vivo aggiunge "Arnis Live" all'elenco multigiocatore in `.minecraft`. Ora lo scrive
  nella cartella del server di Cairn (`beside_the_game` in `live.rs`).
- Senza giocatori collegati i comandi di gioco non toccano i chunk non caricati; il plugin sì, perché li carica.

```sh
CAIRN_ACCEPT_EULA=1 cargo test -p cairn-e2e --test real_admin -- --ignored --nocapture
```

`CAIRN_REAL_VERSION` e `CAIRN_REAL_PROVIDER` scelgono il server.

## Da fare

- Provare con giocatori veri e aprire i mondi nel gioco.
- Generazione da file OpenStreetMap locali, anteprima di grotte e clima.
