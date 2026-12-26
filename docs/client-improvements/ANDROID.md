# Android

Ramo `private/android-client-improvements`, versione 0.4.1-beta. Problemi risolti: A01-A08 in [STATUS.md](STATUS.md).

## Verifiche

| Controllo | Risultato |
|---|---|
| Test senza dispositivo | superati (backup, ripristino interrotto, archivio dei server) |
| Test su emulatore Android 13 x86_64 | 8 superati, con server Paper 26.3 e Fabric 26.4.1 veri: avvio, backup a server acceso, arresto |
| Java incluso | parte sull'emulatore |
| Aggiornamento da 0.4.0 a 0.4.1 | mondo ed elenco dei server conservati |
| App chiusa da Android | torna sulla stessa schermata |
| Telefono piccolo, orizzontale, tablet, tastiera | nessun testo tagliato, nessun crash |
| APK per dispositivi ARM | compilato e firma valida. **Non avviato**: l'emulatore è x86_64 |

## Dimensioni

| | 0.4.0 pubblicata | 0.4.1 |
|---|---|---|
| APK | 77.887.217 byte | 77.881.241 byte |

L'APK non è dimagrito. Quasi tutto è Java: circa 38 MB per ARM a 64 bit e 36 MB per ARM a 32 bit, e dentro pesa il file
`lib/modules`. Per ridurlo si possono togliere moduli con `jlink`, ma plugin e mod possono usarli: va fatto solo
potendo provare server veri. In alternativa, due APK separati peserebbero circa la metà ciascuno.

## Da sapere

- **Firma:** l'APK di prova ha la chiave di debug di questo PC e non si installa sopra la beta pubblica. La chiave della beta sta nella
  cache di GitHub Actions del repository pubblico. Se GitHub la elimina, nessuno potrà più aggiornare senza
  disinstallare: conviene farne una copia sicura e usare una chiave di rilascio.
- **`targetSdk` 28:** da 29 Android vieta di avviare programmi estratti dall'app, quindi Java. Esclude il Play Store.
- Il server resta acceso solo finché Android lo permette: dipende dal produttore e dalle impostazioni della batteria.
