# Compilare

| Parte | Strumenti | Comando |
|---|---|---|
| Windows | Rust 1.89+, Node 24+, Visual Studio Build Tools (C++) | `crea-installer.bat` |
| macOS | Mac Apple Silicon, macOS 26, Xcode 26, Rust | `bash build-mac.command` |
| Android | JDK 17 o 21, Android SDK 35, Python 3 | `python fetch-jre.py`, poi `./gradlew assembleDeviceRelease` in `apps/android` |

Le dipendenze sono bloccate da `Cargo.lock`, `package-lock.json` e, nel ramo Android, `jre.lock.json`. Termux conserva solo la versione corrente
dei pacchetti: se una sparisce, `fetch-jre.py` si ferma e chiede di aggiornare il blocco con `--update`.
