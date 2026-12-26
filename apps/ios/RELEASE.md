**Cairn per iPhone e iPad: beta sperimentale, appena nata.**

Un'unica app per iPhone e iPad (anche con chip M) con iOS 17 o successivo.

Cosa fa:
- **Telecomando:** accendi, spegni e leggi la console dei server di Cairn sul PC, sul Mac o su un tablet Android, nella stessa rete Wi-Fi. Sul dispositivo con i server attiva il telecomando e copia nell'app indirizzo e codice.
- **Server sul dispositivo (sperimentale):** un server Vanilla dentro l'iPhone o l'iPad. Richiede il JIT (StikDebug o SideStore) e può chiudersi all'improvviso.

Come si installa:
- l'IPA non è firmato e non viene dall'App Store: si installa con SideStore o AltStore;
- con un Apple ID gratuito va rinnovato ogni 7 giorni;
- sui dispositivi più recenti con iOS 26, in StikDebug assegna a Cairn lo script `UniversalJIT26.js`, che l'app copia nella sua cartella in File.

Non è ancora stata aperta su un iPhone o iPad veri: aspettati problemi e segnalali.

Questa app è distribuita con licenza GPL-3.0 e riprende codice di [Amethyst iOS](https://github.com/AngelAuraMC/Amethyst-iOS), da cui viene anche il Java incluso (OpenJDK 25, GPLv2 con Classpath Exception). Dettagli in [NOTICE.md](https://github.com/gigio820373/client-server-minecraft/blob/main/apps/ios/NOTICE.md).

Cairn non è un prodotto ufficiale Minecraft. Non è approvato né associato a Mojang o Microsoft.
