# Cairn sul Mac: come farlo partire

Se vuoi solo usare Cairn, scarica il DMG dalla pagina delle versioni (vedi il README).
Qui sotto ci sono i passi per compilarlo da te.

## Cosa serve

- Un Mac con chip Apple (M1 o successivo). I Mac Intel non vanno.
- macOS 26 o successivo (menu Apple > Informazioni su questo Mac).
- Xcode 26, dall'App Store. Aprilo una volta e accetta la licenza.
- Rust, da https://rustup.rs (poi chiudi e riapri il Terminale).
- Internet, la prima volta.

## Passi

1. Copia la cartella del progetto sul Mac. Le cartelle `target` e `node_modules` puoi lasciarle.
2. Apri **Terminale**, scrivi `cd ` (con lo spazio), trascina la cartella nella finestra e premi Invio.
3. Scrivi `bash build-mac.command` e aspetta. La prima volta ci vogliono diversi minuti.
4. Alla fine deve comparire `ESITO: OK`. L'app è in `apps/macos/build`, insieme a `Cairn.dmg`.
5. Trascina `Cairn.app` in Applicazioni e aprila.

## La compilazione si ferma

| Messaggio | Cosa fare |
|---|---|
| `manca Xcode 26` o errori su `swift` | Apri Xcode una volta. Poi: `sudo xcode-select -s /Applications/Xcode.app/Contents/Developer` |
| Si parla di licenza (`license`) | `sudo xcodebuild -license accept` |
| `manca Rust` | Installa da rustup.rs e riapri il Terminale |
| `serve macOS 26` | Aggiorna il Mac: Impostazioni di Sistema > Generali > Aggiornamento Software |
| `ESITO: ERRORE (test)` o `(compilazione ...)` | Mandami il file `verifica-mac.log` |

Quando `sudo` chiede la password, scrivila e premi Invio: non si vede mentre digiti.

## L'app non si apre

L'app non ha la firma ufficiale Apple. Sul Mac dove l'hai compilata di solito si apre; se l'hai
copiata o scaricata da un altro, macOS la blocca.

**"Apple non può verificare..." oppure "sviluppatore non identificato"**

1. Prova ad aprirla, poi chiudi l'avviso.
2. Vai in Impostazioni di Sistema > Privacy e sicurezza.
3. In basso premi **Apri comunque**.

**"Cairn è danneggiata", oppure il pulsante non c'è**

Nel Terminale:

    xattr -dr com.apple.quarantine /Applications/Cairn.app

Fallo solo con l'app compilata da te o di cui sai la provenienza.

**Si chiude subito**

Avviala dal Terminale e mandami quello che scrive:

    /Applications/Cairn.app/Contents/MacOS/CairnApp

## L'app si apre ma dice che il motore non parte

1. Premi **Avvia il motore**.
2. Se non va, chiudi l'app, scrivi `pkill cairnd` nel Terminale e riaprila. Attenzione: fallo a
   server spenti.
3. Se ancora non va, mandami il registro. Si apre con:

       open -R "$HOME/Library/Application Support/Cairn/daemon.log"

## Il server non parte o gli amici non entrano

- **"port is already in use"**: un altro programma usa la porta. Vedi quale con
  `lsof -i :25565`, oppure cambia porta.
- **Richiesta di connessioni in entrata o di rete locale**: premi Consenti. Si cambia poi in
  Impostazioni di Sistema > Rete > Firewall e Privacy e sicurezza > Rete locale.
- **Il server si blocca all'avvio**: apri la scheda Console e mandami le ultime righe.

## Cosa mandarmi se non riesci

Il messaggio esatto (va bene una foto), più `verifica-mac.log` se l'errore è in compilazione o
`daemon.log` se è nell'app. Non mandare il file `remote.json`: contiene i token dei bot.
