//! Messages produced by the Rust side (errors, password prompt), in EN / IT / ES / DE.
//! The UI texts live in ui/i18n.js.

use std::sync::RwLock;

pub const LANGS: [&str; 4] = ["en", "it", "es", "de"];
static LANG: RwLock<&'static str> = RwLock::new("en");

pub fn normalize(code: &str) -> &'static str {
    let c = code.trim().to_lowercase();
    LANGS.iter().copied().find(|l| c.starts_with(l)).unwrap_or("en")
}

pub fn set_lang(code: &str) {
    if let Ok(mut l) = LANG.write() {
        *l = normalize(code);
    }
}

pub fn lang() -> &'static str {
    LANG.read().map(|l| *l).unwrap_or("en")
}

fn idx() -> usize {
    LANGS.iter().position(|l| *l == lang()).unwrap_or(0)
}

/// Translated message; `{0}`, `{1}`… are replaced by `args`.
pub fn tf(key: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut s = table(key)[idx()].to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), &a.to_string());
    }
    s
}

pub fn t(key: &str) -> String {
    tf(key, &[])
}

fn table(key: &str) -> [&'static str; 4] {
    match key {
        // --- GitHub / catalog
        "gh_connect" => [
            "Could not connect to GitHub ({0})",
            "Connessione a GitHub non riuscita ({0})",
            "No se pudo conectar con GitHub ({0})",
            "Verbindung zu GitHub fehlgeschlagen ({0})",
        ],
        "gh_no_release" => [
            "No public release: the repository is private or has no releases yet.",
            "Nessuna release pubblica: il repository è privato o non ha ancora release.",
            "No hay ninguna versión pública: el repositorio es privado o aún no tiene versiones.",
            "Kein öffentliches Release: Das Repository ist privat oder hat noch keine Releases.",
        ],
        "gh_rate" => [
            "Too many requests to GitHub: please try again in a few minutes.",
            "Troppe richieste a GitHub in poco tempo: riprova tra qualche minuto.",
            "Demasiadas solicitudes a GitHub: inténtalo de nuevo en unos minutos.",
            "Zu viele Anfragen an GitHub: Bitte in ein paar Minuten erneut versuchen.",
        ],
        "gh_status" => [
            "GitHub replied with error {0}.",
            "GitHub ha risposto con errore {0}.",
            "GitHub respondió con el error {0}.",
            "GitHub hat mit Fehler {0} geantwortet.",
        ],
        "gh_bad_response" => [
            "Invalid response from GitHub ({0})",
            "Risposta di GitHub non valida ({0})",
            "Respuesta de GitHub no válida ({0})",
            "Ungültige Antwort von GitHub ({0})",
        ],
        "bad_pattern" => [
            "Invalid asset pattern: {0}",
            "Pattern asset non valido: {0}",
            "Patrón de archivo no válido: {0}",
            "Ungültiges Dateimuster: {0}",
        ],
        "no_asset" => [
            "The latest release has no package for this system.",
            "L'ultima release non contiene il pacchetto per questo sistema.",
            "La última versión no incluye el paquete para este sistema.",
            "Das neueste Release enthält kein Paket für dieses System.",
        ],
        // --- install flow
        "busy" => [
            "Another installation is in progress: please wait for it to finish.",
            "C'è già un'installazione in corso: attendi che finisca.",
            "Ya hay una instalación en curso: espera a que termine.",
            "Es läuft bereits eine Installation: Bitte warten, bis sie fertig ist.",
        ],
        "not_in_catalog" => [
            "Plug-in not found in the catalog.",
            "Plug-in non trovato nel catalogo.",
            "Plug-in no encontrado en el catálogo.",
            "Plug-in nicht im Katalog gefunden.",
        ],
        "not_for_system" => [
            "This plug-in is not available for your system.",
            "Questo plug-in non è disponibile per il tuo sistema.",
            "Este plug-in no está disponible para tu sistema.",
            "Dieses Plug-in ist für dein System nicht verfügbar.",
        ],
        "download_failed" => [
            "Download failed: {0}",
            "Download non riuscito: {0}",
            "La descarga ha fallado: {0}",
            "Download fehlgeschlagen: {0}",
        ],
        "download_status" => [
            "Download failed (error {0}).",
            "Download non riuscito (errore {0}).",
            "La descarga ha fallado (error {0}).",
            "Download fehlgeschlagen (Fehler {0}).",
        ],
        "download_interrupted" => [
            "Download interrupted: {0}",
            "Download interrotto: {0}",
            "Descarga interrumpida: {0}",
            "Download unterbrochen: {0}",
        ],
        "empty_package" => [
            "The package contains no plug-ins for this system.",
            "Nel pacchetto non ci sono plug-in per questo sistema.",
            "El paquete no contiene plug-ins para este sistema.",
            "Das Paket enthält keine Plug-ins für dieses System.",
        ],
        "internal" => [
            "Internal error: {0}",
            "Errore interno: {0}",
            "Error interno: {0}",
            "Interner Fehler: {0}",
        ],
        "not_installed" => [
            "The plug-in does not appear to be installed.",
            "Il plug-in non risulta installato.",
            "El plug-in no parece estar instalado.",
            "Das Plug-in scheint nicht installiert zu sein.",
        ],
        "bad_url" => ["Invalid address.", "Indirizzo non valido.", "Dirección no válida.", "Ungültige Adresse."],
        "path_not_allowed" => [
            "Path not allowed: {0}",
            "Percorso non consentito: {0}",
            "Ruta no permitida: {0}",
            "Pfad nicht erlaubt: {0}",
        ],
        "save_state" => [
            "Could not save the installed list: {0}",
            "Impossibile salvare lo stato: {0}",
            "No se pudo guardar la lista de instalados: {0}",
            "Liste der Installationen konnte nicht gespeichert werden: {0}",
        ],
        "archive_damaged" => [
            "Damaged archive: {0}",
            "Archivio danneggiato: {0}",
            "Archivo dañado: {0}",
            "Beschädigtes Archiv: {0}",
        ],
        "prompt_install" => [
            "Alpha Plugin Manager wants to install {0} {1}.",
            "Alpha Plugin Manager vuole installare {0} {1}.",
            "Alpha Plugin Manager quiere instalar {0} {1}.",
            "Alpha Plugin Manager möchte {0} {1} installieren.",
        ],
        "prompt_uninstall" => [
            "Alpha Plugin Manager wants to uninstall {0}.",
            "Alpha Plugin Manager vuole disinstallare {0}.",
            "Alpha Plugin Manager quiere desinstalar {0}.",
            "Alpha Plugin Manager möchte {0} deinstallieren.",
        ],
        "prompt_update_app" => [
            "Alpha Plugin Manager wants to update itself to version {0}.",
            "Alpha Plugin Manager vuole aggiornarsi alla versione {0}.",
            "Alpha Plugin Manager quiere actualizarse a la versión {0}.",
            "Alpha Plugin Manager möchte sich auf Version {0} aktualisieren.",
        ],
        "cannot_prompt" => [
            "Could not ask for the password: {0}",
            "Impossibile chiedere la password: {0}",
            "No se pudo pedir la contraseña: {0}",
            "Passwortabfrage nicht möglich: {0}",
        ],
        "cancelled_mac" => [
            "Cancelled: your Mac password is required.",
            "Operazione annullata: serve la password del Mac.",
            "Operación cancelada: se necesita la contraseña del Mac.",
            "Abgebrochen: Das Mac-Passwort ist erforderlich.",
        ],
        "cancelled_win" => [
            "Cancelled: administrator permission is required.",
            "Operazione annullata: serve l'autorizzazione di amministratore.",
            "Operación cancelada: se necesita permiso de administrador.",
            "Abgebrochen: Administratorrechte sind erforderlich.",
        ],
        "copy_failed" => [
            "Copy failed: {0}",
            "Copia non riuscita: {0}",
            "La copia ha fallado: {0}",
            "Kopieren fehlgeschlagen: {0}",
        ],
        "no_powershell" => [
            "Could not start PowerShell: {0}",
            "Impossibile avviare PowerShell: {0}",
            "No se pudo iniciar PowerShell: {0}",
            "PowerShell konnte nicht gestartet werden: {0}",
        ],
        "script_failed" => [
            "The installer stopped with an error: {0}",
            "L'installer si è fermato con un errore: {0}",
            "El instalador se detuvo con un error: {0}",
            "Das Installationsprogramm wurde mit einem Fehler beendet: {0}",
        ],
        "no_script" => [
            "The package does not contain its installer ({0}).",
            "Il pacchetto non contiene il suo installer ({0}).",
            "El paquete no contiene su instalador ({0}).",
            "Das Paket enthält sein Installationsprogramm nicht ({0}).",
        ],
        // --- licenses
        "lic_holder" => [
            "Please enter the license holder's name.",
            "Inserisci il nome dell'intestatario.",
            "Introduce el nombre del titular.",
            "Bitte den Namen des Lizenzinhabers eingeben.",
        ],
        "lic_email" => [
            "Invalid email address.",
            "Indirizzo email non valido.",
            "Dirección de correo no válida.",
            "Ungültige E-Mail-Adresse.",
        ],
        "lic_no_key" => [
            "This build of the app cannot issue licenses (signing key not configured).",
            "Questa versione dell'app non può emettere licenze (chiave di firma non configurata).",
            "Esta versión de la app no puede emitir licencias (clave de firma no configurada).",
            "Diese App-Version kann keine Lizenzen ausstellen (Signaturschlüssel fehlt).",
        ],
        "lic_folder" => [
            "Could not create the licenses folder: {0}",
            "Impossibile creare la cartella licenze: {0}",
            "No se pudo crear la carpeta de licencias: {0}",
            "Lizenzordner konnte nicht erstellt werden: {0}",
        ],
        "lic_save" => [
            "Could not save the license: {0}",
            "Impossibile salvare la licenza: {0}",
            "No se pudo guardar la licencia: {0}",
            "Lizenz konnte nicht gespeichert werden: {0}",
        ],
        "lic_unreadable" => [
            "License saved but not readable.",
            "Licenza salvata ma non leggibile.",
            "Licencia guardada pero no legible.",
            "Lizenz gespeichert, aber nicht lesbar.",
        ],
        // --- self update
        "upd_none" => [
            "You already have the latest version.",
            "Hai già l'ultima versione.",
            "Ya tienes la última versión.",
            "Du hast bereits die neueste Version.",
        ],
        "upd_dmg" => [
            "The app is running from the disk image: drag it to Applications first, then update.",
            "L'app è in esecuzione dall'immagine disco: trascinala prima in Applicazioni, poi aggiorna.",
            "La app se está ejecutando desde la imagen de disco: arrástrala primero a Aplicaciones y luego actualiza.",
            "Die App läuft vom Disk-Image: Ziehe sie zuerst in „Programme“ und aktualisiere dann.",
        ],
        "upd_no_bundle" => [
            "Could not locate the installed app.",
            "Impossibile trovare l'app installata.",
            "No se encontró la app instalada.",
            "Die installierte App wurde nicht gefunden.",
        ],
        "upd_launch" => [
            "Could not start the installer: {0}",
            "Impossibile avviare l'installer: {0}",
            "No se pudo iniciar el instalador: {0}",
            "Installationsprogramm konnte nicht gestartet werden: {0}",
        ],
        _ => [key_leak(), key_leak(), key_leak(), key_leak()],
    }
}

fn key_leak() -> &'static str {
    "Unexpected error."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_codes() {
        assert_eq!(normalize("it-IT"), "it");
        assert_eq!(normalize("DE"), "de");
        assert_eq!(normalize("fr"), "en");
    }

    #[test]
    fn formats_args_and_languages() {
        set_lang("es");
        assert_eq!(tf("gh_status", &[&404]), "GitHub respondió con el error 404.");
        set_lang("en");
        assert_eq!(tf("prompt_install", &[&"Alpha D-NOX", &"1.2.0"]), "Alpha Plugin Manager wants to install Alpha D-NOX 1.2.0.");
    }
}
