# Android

Ramo `private/android-arnis-admin`: tutto `private/windows-arnis-admin` più i commit solo Android di
`private/android-client-improvements`. Versione 0.5.0-beta (codice 6).

## Cosa c'è

- **Mondi** (`Worlds.kt`, `Level.kt`): importa ed esporta .zip, usa un mondo in un server, ricomincia da un seed, cestino. Cambiare mondo è uno
  spostamento: quello di prima passa fra i mondi messi da parte. Gli spostamenti sono scritti prima in `worlds.journal` e annullati
  all'avvio se Android ha chiuso l'app a metà.
- **Impostazioni** (`Properties.kt`): lo stesso elenco del computer, a server spento, con un backup prima di salvare.
- **Mappe** (`LinkScreen.kt`): da Telecomando si chiede a un computer con Cairn 0.8 un mondo da un posto vero.

## Limiti

- **Arnis non gira su Android:** gli autori non pubblicano un programma per questo sistema. Il mondo nasce sul computer; per usarlo sul
  telefono si esporta il .zip e si importa qui.
- Dal telefono si sceglie un quadrato attorno a un posto, non una forma disegnata.
- L'amministrazione live non c'è: il plugin parla solo con programmi dello stesso computer.
- `online-mode`, indirizzo e porta non si cambiano dall'elenco: li gestiscono la scheda Amici e l'avvio.
- I mondi Bedrock si riconoscono e si rifiutano.

## Verifiche

| Controllo | Esito |
|---|---|
| Test senza dispositivo | 21 superati |
| Test sull'emulatore Android 13 x86_64, con server Paper 26.3 e Fabric 26.4.1 veri | 8 superati (GitHub, 27 dicembre 2026) |
| Salvare un'impostazione, scambiare due mondi di Arnis | provati sull'emulatore, file controllati |
| Mappa chiesta dal telefono | provata sull'emulatore con motore e Arnis veri (San Marino, 243 blocchi, inverno) |
| App ridotta, come la riceverebbero le persone | si apre e resta aperta sull'emulatore |
| Lint di Android | nessun errore |
| APK per dispositivi ARM | compilato. **Mai avviato**: l'emulatore è x86_64 |

I limiti di firma, `targetSdk` e batteria sono in `docs/client-improvements/ANDROID.md`.
