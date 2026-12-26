# Test

| Cosa | Comando |
|---|---|
| Motore | `cargo build --workspace`, poi `cargo test --workspace` |
| Interfaccia Windows | `npm test` in `apps/desktop` |
| Android senza dispositivo | `./gradlew testDeviceReleaseUnitTest` in `apps/android` |
| Android su emulatore | `bash emulator.sh`. **Installa su tutti i dispositivi collegati ad `adb`**: imposta `ANDROID_SERIAL` |
| Vulnerabilità | `cargo audit`, `npm audit` |

I test del motore usano un server finto e cartelle temporanee. Quelli con server veri partono solo dopo l'accettazione
dell'EULA di Minecraft.
