import Foundation

/// The engine speaks English to the command line: here is what people read.
/// The Windows app has the same list in `apps/desktop/src/messages.ts`.
enum Messages {
    private static let errors: [(pattern: String, italian: String)] = [
        (#"^port (\d+) is already in use.*"#, "La porta $1 è già occupata da un altro programma o server: cambiala oppure chiudi l'altro."),
        (#"^stop the (?:server|instance) first.*"#, "Prima ferma il server."),
        (#"^start the server first.*"#, "Prima avvia il server."),
        (#"^start the server once first.*"#, "Prima avvia il server almeno una volta."),
        (#"^instance is already running.*"#, "Il server è già acceso."),
        (#"^instance is not running.*"#, "Il server è spento."),
        (#"^no such instance.*"#, "Questo server non esiste più."),
        (#"^another backup or restore is running.*"#, "C'è già un backup o un ripristino in corso per questo server."),
        (#"^wait for the backup to finish.*"#, "Aspetta che finisca il backup."),
        (#"^the server files are being changed.*"#, "Cairn sta cambiando i file del server: aspetta un momento."),
        (#"^the server did not confirm the save.*"#, "Il server non ha confermato il salvataggio: riprova quando ha finito di avviarsi."),
        (#"^the backup copy of (.+?) is damaged.*"#, "Il backup è rovinato ($1): non ho toccato il server."),
        (#"^the backup is missing (.+?):.*"#, "Nel backup manca $1: non ho toccato il server."),
        (#"^the supervisor did not start in time.*"#, "Il server non è partito in tempo: riprova."),
        (#"^creating instance '(.+?)'.*UNIQUE.*"#, "Esiste già un server che si chiama $1: scegli un altro nome."),
        (#"^name is empty.*"#, "Dai un nome al server."),
        (#"^choose a port from 1024 up.*"#, "Scegli una porta da 1024 in su."),
        (#"^at least 512 MB are required.*"#, "Servono almeno 512 MB."),
        (#"^java did not answer.*"#, "Java non risponde."),
        (#"^downloading .*checksum mismatch.*"#, "Un file scaricato è arrivato rovinato ed è stato scartato: riprova."),
    ]

    private static let stages: [String: String] = [
        "queued": "In coda",
        "resolving version": "Cerco la versione",
        "downloading server": "Scarico il server",
        "downloading mods": "Scarico le mod",
        "reading the modpack": "Leggo il modpack",
        "analysing mods": "Controllo le mod",
        "asking CurseForge for the file list": "Chiedo i file a CurseForge",
        "asking Modrinth about server support": "Chiedo a Modrinth quali mod servono al server",
        "asking the server to save": "Chiedo al server di salvare",
        "saving files": "Copio i file",
        "restoring": "Ripristino",
        "installing": "Installo",
    ]

    static func explain(_ text: String) -> String {
        // "(?s)": what follows the known words may be on more lines.
        for (pattern, italian) in errors {
            let whole = "(?s)" + pattern
            if text.range(of: whole, options: .regularExpression) != nil {
                return text.replacingOccurrences(of: whole, with: italian, options: .regularExpression)
            }
        }
        if text.contains("error sending request") || text.contains("dns error") {
            return "Non riesco a scaricare: controlla la connessione a Internet e riprova."
        }
        return text
    }

    static func stage(_ text: String) -> String {
        if let known = stages[text] { return known }
        return text
            .replacingOccurrences(of: #"^downloading Java (\d+)$"#, with: "Scarico Java $1", options: .regularExpression)
            .replacingOccurrences(of: #"^running the (.+) installer$"#, with: "Installo $1", options: .regularExpression)
    }
}
