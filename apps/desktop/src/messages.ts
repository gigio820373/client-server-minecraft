/** The engine speaks English to the command line: here is what people read. */
const ERRORS: [RegExp, string][] = [
  [/^port (\d+) is already in use.*/s, "La porta $1 è già occupata da un altro programma o server: cambiala oppure chiudi l'altro."],
  [/^(stop the (server|instance) first).*/s, "Prima ferma il server."],
  [/^start the server first.*/s, "Prima avvia il server."],
  [/^start the server once first.*/s, "Prima avvia il server almeno una volta."],
  [/^instance is already running.*/s, "Il server è già acceso."],
  [/^instance is not running.*/s, "Il server è spento."],
  [/^no such instance.*/s, "Questo server non esiste più."],
  [/^another backup or restore is running.*/s, "C'è già un backup o un ripristino in corso per questo server."],
  [/^wait for the backup to finish.*/s, "Aspetta che finisca il backup."],
  [/^the server files are being changed.*/s, "Cairn sta cambiando i file del server: aspetta un momento."],
  [/^the server did not confirm the save.*/s, "Il server non ha confermato il salvataggio: riprova quando ha finito di avviarsi."],
  [/^nothing was changed: the backup made first failed:? ?/s, "Non ho cambiato niente, perché il backup di sicurezza non è riuscito. "],
  [/^the backup copy of (.+?) is damaged.*/s, "Il backup è rovinato ($1): non ho toccato il server."],
  [/^the backup is missing (.+?):.*/s, "Nel backup manca $1: non ho toccato il server."],
  [/^the supervisor did not start in time.*/s, "Il server non è partito in tempo: riprova."],
  [/^creating instance '(.+?)'.*UNIQUE.*/s, "Esiste già un server che si chiama $1: scegli un altro nome."],
  [/^name is empty.*/s, "Dai un nome al server."],
  [/^choose a port from 1024 up.*/s, "Scegli una porta da 1024 in su."],
  [/^at least 512 MB are required.*/s, "Servono almeno 512 MB."],
  [/^java did not answer.*/s, "Java non risponde."],
  [/^downloading .*checksum mismatch.*/s, "Un file scaricato è arrivato rovinato ed è stato scartato: riprova."],
  [/^(cairnd is not running|cairnd closed the connection).*/s, "Il motore di Cairn non risponde."],
  [/^cairnd did not start; see (.+)$/s, "Il motore di Cairn non è partito. I dettagli sono in $1"],
];

/** Network failures may be wrapped by what was being done. */
const OFFLINE = /error sending request|dns error|requesting https:/;
const DISK = /spazio su disco insufficiente: [^:]+$/;

export function explain(error: unknown): string {
  const text = String(error).replace(/^Error: /, "");
  const disk = text.match(DISK);
  if (disk) return disk[0][0].toUpperCase() + disk[0].slice(1) + ".";
  for (const [pattern, italian] of ERRORS) {
    if (pattern.test(text)) return text.replace(pattern, italian).trim();
  }
  if (OFFLINE.test(text)) return "Non riesco a scaricare: controlla la connessione a Internet e riprova.";
  return text.charAt(0).toUpperCase() + text.slice(1);
}

const STAGES: Record<string, string> = {
  queued: "In coda",
  "resolving version": "Cerco la versione",
  "downloading server": "Scarico il server",
  "downloading mods": "Scarico le mod",
  "reading the modpack": "Leggo il modpack",
  "analysing mods": "Controllo le mod",
  "asking CurseForge for the file list": "Chiedo i file a CurseForge",
  "asking Modrinth about server support": "Chiedo a Modrinth quali mod servono al server",
  "asking the server to save": "Chiedo al server di salvare",
  "saving files": "Copio i file",
  restoring: "Ripristino",
  installing: "Installo",
};

export function stage(text: string): string {
  return (
    STAGES[text] ??
    text.replace(/^downloading Java (\d+)$/, "Scarico Java $1").replace(/^running the (.+) installer$/, "Installo $1")
  );
}
