# macOS

Ramo `private/macos-client-improvements`, versione 0.6.1. Parte da `main` più i 2 commit di `release/mac-0.6.0`, cioè la
versione Mac pubblicata, che in `main` non c'era. Correzioni del motore in comune con Windows, più M01-M04 in [STATUS.md](STATUS.md).

## Verifiche

| Controllo | Risultato |
|---|---|
| Motore Rust per `aarch64-apple-darwin` | clippy pulito, da Windows (senza link e con un compilatore C fittizio per SQLite) |
| Sintassi Swift | corretta secondo un parser. **Non è una compilazione**: tipi e API non sono controllati |
| `build-mac.command` | sintassi corretta, mai eseguito dopo le modifiche |
| Compilazione, test, DMG, avvio | **non eseguiti**: serve un Mac |

Il workflow `mac` compila, prova il motore, controlla architettura arm64, firma locale e DMG, e conserva l'artefatto.
Usa `macos-26`: verifica che il piano del repository privato lo offra. In passato alcuni job Mac sono scaduti perché
GitHub non aveva macchine libere: non è un errore del codice.

## Firma e notarizzazione

Oggi la firma è solo locale (ad hoc): sugli altri Mac Gatekeeper chiede di autorizzare l'app. Per una versione firmata:

1. Iscrizione all'Apple Developer Program e certificato **Developer ID Application**.
2. Firma dei programmi interni (`cairnd`, `cairn-shim`, `cairn`) e poi dell'app, con `codesign --options runtime --timestamp`.
3. `xcrun notarytool submit Cairn.dmg --keychain-profile <profilo> --wait`.
4. `xcrun stapler staple Cairn.dmg`, poi `spctl -a -t open --context context:primary-signature -v Cairn.dmg`.

Certificati e password vanno nei segreti di GitHub o nel portachiavi, mai nel repository.

## Limiti

- Solo Apple Silicon e macOS 26.
- Memoria e avvio non misurati.
