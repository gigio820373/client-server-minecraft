# Trailer di Cairn (Remotion)

Trailer di 2 minuti e 30 secondi in due formati veri, non ritagliati:

| Composizione | Formato | Per |
|---|---|---|
| `MinecraftTrailerHorizontal` | 1920×1080 (16:9) | YouTube, GitHub, presentazioni |
| `MinecraftTrailerVertical` | 1080×1920 (9:16) | TikTok, Reels, Shorts |

Ogni scena legge le dimensioni con `useVideoConfig()` e cambia davvero disposizione. In 9:16 restano liberi
il 20% in basso e il 13% a destra, dove le app mettono didascalie e pulsanti.

## Comandi

Serve [Node.js](https://nodejs.org) 18 o successivo.

```
npm install
npm start                  # apre Remotion Studio
npm run render:horizontal  # out/cairn-trailer-16x9.mp4
npm run render:vertical    # out/cairn-trailer-9x16.mp4
npm run render:all         # entrambi, uno dopo l'altro
npm run render:preview     # anteprima veloce a 30 fps
```

## Musica

La colonna sonora non è nel repository: metti la tua traccia in `public/audio/trailer.mp3`
(il trailer è montato su "The Weight of Dedication", 2:25). Senza il file il video esce muto.

In `src/config/timeline.ts`, sotto `MUSIC`, puoi cambiare da quale secondo parte (`startAt`), da che punto
della traccia (`trimFrom`), il volume, le dissolvenze e gli abbassamenti di volume (`duck`).

Effetti sonori facoltativi: `public/audio/sfx/hit.mp3` suona sui tre colpi (0:22, 1:09, 2:13),
`public/audio/sfx/whoosh.mp3` su ogni transizione.

## Struttura

- `src/config/timeline.ts`: tutte le scene con inizio e fine in secondi. Le transizioni si sovrappongono
  attorno al confine tra due scene, quindi non cambiano la durata; `checkTimeline()` blocca il progetto se il
  totale non fa esattamente 150 secondi. `FPS` vale 60 (30 con `REMOTION_FPS=30`).
- `src/config/theme.ts`: i colori veri delle app di Cairn.
- `src/components/`: terminale che scrive, grafici, finestra dell'app, telefono, città, testo cinetico.
- `src/scenes/`: le scene dei cinque atti.

| Tempo | Atto |
|---|---|
| 0:00–0:22 | Il problema: comandi Java, hosting, lag |
| 0:22–0:35 | Il reveal di Cairn |
| 0:35–1:53 | Le funzioni, con la mappa vera di Arnis sul climax (1:09) |
| 1:53–2:13 | Sotto il cofano e risultati |
| 2:13–2:30 | Montaggio finale e schermata di chiusura |

I tempi seguono la musica: il primo colpo (0:22) è il reveal, il silenzio a 1:07 porta alla mappa,
la salita finale (2:13) è il montaggio.

## Note

- I dati a schermo (log, metriche, nomi) sono dimostrativi e non contengono indirizzi o percorsi reali.
  Il grafico dei 20 TPS lo dice anche a schermo.
- La mappa e la città a blocchi sono disegnate da zero: non sono tessere di OpenStreetMap né un mondo
  generato davvero. I crediti di Arnis e di OpenStreetMap compaiono comunque nella scena e alla fine.
- Nessun logo, texture o personaggio di Minecraft: il nome compare solo per dire cosa fa Cairn, con la nota
  che non è un prodotto ufficiale.
- Remotion è gratuito per singoli e piccole aziende; le altre aziende hanno bisogno di una
  [licenza](https://www.remotion.dev/license).
- Font: Inter e JetBrains Mono (SIL Open Font License), in `public/fonts`.
