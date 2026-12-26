# Windows

Ramo `private/windows-client-improvements`, versione 0.6.1. Problemi risolti: W01-W19 in [STATUS.md](STATUS.md).

## Verifiche

| Controllo | Risultato |
|---|---|
| Test del motore | 84 unitari e 9 end-to-end superati |
| Server veri: Vanilla e Paper, 1.21.11 e 26.3 | creati, avviati fino a "Done" e fermati |
| Test dell'interfaccia | 13 superati |
| Formattazione, clippy, TypeScript | puliti, anche da un checkout nuovo |
| `cargo audit`, `npm audit` | 0 vulnerabilità; 3 avvisi su librerie Linux non mantenute, non usate su Windows |
| Installazione, aggiornamento da 0.6.0 e disinstallazione con un server acceso | superati (`/S`, server finto) |
| Percorsi con Unicode, spazi e 216 caratteri | superati. A 251 caratteri il motore non parte |
| Schermate a 1200x800 (100%) e 920x620 (150%) | nessun testo fuori posto, nessun errore |

## Misure

Media di 3 avvii alternati delle due versioni sullo stesso PC, 5 secondi dopo l'avvio. Con così pochi campioni le
differenze di pochi punti percentuali sono indicative.

| Metrica | 0.6.0 | 0.6.1 | Differenza | % | Metodo |
|---|---|---|---|---|---|
| Installer | 5.602.852 byte | 5.757.140 byte | +154.288 | +2,8% | file |
| JavaScript caricato all'avvio | 454 kB | 256 kB | -198 kB | -44% | output di Vite |
| Memoria dell'interfaccia | 203,5 MB | 192,7 MB | -10,8 MB | -5,3% | memoria privata, 8 processi |
| Memoria del motore | 4,0 MB | 4,2 MB | +0,2 MB | +5% | memoria privata |
| Finestra visibile, a caldo | 30-33 ms | 30-31 ms | nessuna | - | avvii 2 e 3 |
| Motore pronto, a caldo | 366-370 ms | 370-376 ms | nessuna | - | avvii 2 e 3 |
| Richieste in 6 s nell'area di notifica | non misurato | 0 (4 a finestra aperta) | - | - | rete della pagina |
| Avvio dopo il riavvio del PC | non misurato | non misurato | - | - | - |

L'installer è un po' più grande soprattutto per le versioni nuove di SQLite e `zip`, che chiudono gli avvisi di sicurezza.

## Limiti

- Con server veri sono provati creazione, avvio e arresto. Backup, ripristino e giocatori collegati solo con il server finto.
- Mai provata su Windows ARM o Windows 10.
- Installer non firmato: SmartScreen avvisa. Serve un certificato Authenticode.
- Le pagine interattive dell'installer non sono state provate. Se si sceglie di disinstallare la versione precedente, dalla 0.6.1
  in poi i server vengono salvati e fermati, dopo una conferma.
- Cartelle in `instances/` senza un server nell'elenco non vengono cancellate: potrebbero contenere un mondo.
