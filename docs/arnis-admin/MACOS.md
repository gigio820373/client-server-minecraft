# macOS

Ramo `private/macos-arnis-admin`: tutto `private/windows-arnis-admin` più i commit solo Mac di `private/macos-client-improvements`
(tranne l'ultimo, di sola documentazione, già superato). Versione 0.8.0.

L'app ha le stesse schermate nuove di Windows: generatore, mondi, impostazioni, live, attività. Motore e plugin sono gli stessi.

| Differenza da Windows | Perché |
|---|---|
| La mappa e la ricerca sono di Apple (MapKit) | c'erano già, e hanno la loro attribuzione |
| I punti della zona non si trascinano: si ridisegna, si toglie l'ultimo punto o si scrivono le coordinate | MapKit in SwiftUI non ha maniglie |
| I profili si salvano e si usano, ma non si esportano in un file | da aggiungere |

## Verifiche

| Controllo | Esito |
|---|---|
| Sintassi Swift, con un parser | 0 errori |
| Nomi dei metodi e delle operazioni, confrontati con motore e plugin | tutti esistenti |
| Campi e tipi dei modelli nuovi, confrontati con risposte vere del motore | 0 differenze |
| Lettura completa di un revisore indipendente | nessun errore di compilazione certo; 12 difetti d'uso e i punti dubbi per il compilatore corretti |
| Compilazione, test del motore, DMG e firma locale, su macOS 26 di GitHub | superati |
| App aperta e schermate guardate | **mai**: serve un Mac |

Il workflow `mac` compila e controlla il DMG a ogni push. Su un repository pubblico il DMG non resta scaricabile.

Arnis per Mac è un programma universale, verificato con la sua impronta. Non è mai stato avviato da Cairn su un Mac.
