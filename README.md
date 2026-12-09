# Alpha Plugin Manager

L'app desktop (macOS + Windows) per **scaricare, aggiornare e attivare** tutti i plug-in Alpha Audio.

| Plug-in | Repository |
|---|---|
| Alpha D-NOX | [djfabiobachata/alpha-d-nox](https://github.com/djfabiobachata/alpha-d-nox) |
| Alpha D-VERX | [djfabiobachata/alpha-d-verx](https://github.com/djfabiobachata/alpha-d-verx) |
| Alpha Monster | [djfabiobachata/Alpha-Monster](https://github.com/djfabiobachata/Alpha-Monster) |
| Alpha COX | [djfabiobachata/Alpha-COX](https://github.com/djfabiobachata/Alpha-COX) |
| Alpha EQxtreme | [djfabiobachata/Alpha-EQxtreme](https://github.com/djfabiobachata/Alpha-EQxtreme) |
| Alpha XLim | [djfabiobachata/Alpha-XLim](https://github.com/djfabiobachata/Alpha-XLim) |
| Alpha XClip | [djfabiobachata/Alpha-XClip](https://github.com/djfabiobachata/Alpha-XClip) |
| Alpha Caribe | [djfabiobachata/Alpha-Caribe](https://github.com/djfabiobachata/Alpha-Caribe) |
| Alpha Synthox | [djfabiobachata/Alpha-Synthox](https://github.com/djfabiobachata/Alpha-Synthox) |
| Alpha Bass8 | [djfabiobachata/Alpha-Bass8](https://github.com/djfabiobachata/Alpha-Bass8) |
| Alpha PerX | [djfabiobachata/Alpha-PerX](https://github.com/djfabiobachata/Alpha-PerX) |
| Alpha DJ Bud (app, solo Mac) | [djfabiobachata/Alpha-DJ-Bud](https://github.com/djfabiobachata/Alpha-DJ-Bud) |

Scarica l'app dalla pagina [Releases](../../releases/latest).

## Come funziona

```
catalog.json (questo repo)          GitHub Releases di ogni plug-in
        │                                      │
        ▼                                      ▼
  Alpha Plugin Manager ── confronta versioni ──► scarica lo zip ──► installa
        │
        └── licenze firmate (Ed25519) ──► ~/Library/Application Support/Alpha Audio/Licenses
                                          %APPDATA%\Alpha Audio\Licenses
```

- **Catalogo**: `catalog.json` elenca i plug-in. L'app lo legge online a ogni avvio, quindi
  per aggiungere un plug-in basta aggiungere una voce qui, senza ripubblicare l'app.
  Se internet non c'è usa la copia inclusa nell'app.
- **Versioni**: per ogni plug-in l'app legge l'ultima *Release* del suo repository e sceglie lo zip
  giusto per il sistema con le espressioni in `assets.macos` / `assets.windows`.
- **Installazione**: cerca nello zip i file `.vst3`, `.clap`, `.component` (AU) e le app standalone e li copia in
  - macOS: `/Library/Audio/Plug-Ins/VST3`, `/Library/Audio/Plug-Ins/CLAP`, `/Library/Audio/Plug-Ins/Components`, `/Applications/Alpha Audio`
  - Windows: `C:\Program Files\Common Files\VST3`, `C:\Program Files\Common Files\CLAP`, `C:\Program Files\Alpha Audio\<plug-in>`

  Sono le cartelle di sistema, viste da tutte le DAW (anche FL Studio e DaVinci Resolve): per questo
  viene chiesta la password del Mac / l'autorizzazione di Windows. Le vecchie copie nelle cartelle
  utente (`~/Library/Audio/Plug-Ins/...`) vengono tolte per non vedere il plug-in due volte.
- **Licenze**: oggi gratuite. Nome + email → l'app crea una licenza firmata con Ed25519.
  I plug-in potranno verificarla offline con la chiave pubblica `keys/license-public.key`.
  Formato e codice di verifica: [docs/LICENZE.md](docs/LICENZE.md).

## Aggiungere un plug-in al catalogo

1. Il repository del plug-in deve essere **pubblico** e pubblicare una Release con uno zip per sistema.
2. Aggiungi una voce in `catalog.json`:

```json
{
  "id": "alpha-nuovo",
  "name": "Alpha Nuovo",
  "tagline": "Cosa fa, in breve",
  "category": "Effetti",
  "description": "Descrizione completa.",
  "repo": "djfabiobachata/alpha-nuovo",
  "image": "https://raw.githubusercontent.com/djfabiobachata/alpha-nuovo/main/docs/screenshot.png",
  "formats": ["VST3", "AU"],
  "bundles": ["Alpha Nuovo"],
  "assets": { "macos": "^Alpha-Nuovo-macOS\\.zip$", "windows": "^Alpha-Nuovo-Windows\\.zip$" }
}
```

## Aggiungere un'app con il suo installer

Le app che si installano con uno script proprio (come Alpha DJ Bud) vanno nella lista `apps` del catalogo,
così le versioni del Manager precedenti alla 1.2.0 le ignorano. Campi in più rispetto ai plug-in:

```json
"install": "script",
"script": { "macos": "Install Alpha DJ Bud.command" },
"detect": ["~/Applications/Alpha DJ Bud.app"]
```

Il Manager scarica lo zip, esegue lo script come utente (senza password) e riconosce l'app installata,
con la sua versione, dal percorso in `detect`. La disinstallazione toglie solo quei percorsi e lascia i dati dell'utente.

## Pubblicare una nuova versione dell'app

Alza `version` in `src-tauri/tauri.conf.json` **e** in `src-tauri/Cargo.toml`, poi fai push su `main`:
GitHub Actions compila macOS (Universal) e Windows e pubblica la Release. Gli utenti vedono
l'avviso "nuova versione disponibile" dentro l'app.

Il secret `ALPHA_LICENSE_SIGNING_KEY` (Settings → Secrets and variables → Actions) contiene la chiave
privata che firma le licenze: senza, l'app compila ma non può attivare licenze.

## Sviluppo

Tauri 2 (Rust) + interfaccia HTML/CSS/JS senza dipendenze (`ui/`).

```bash
cd src-tauri
cargo test
npx @tauri-apps/cli@2 dev
```

Per vedere solo la grafica basta aprire `ui/index.html` in un browser: usa dati di prova
(`?lang=it|es|de` per la lingua, `?mgr=1` per l'avviso di aggiornamento).

## Lingue

Inglese predefinito, più italiano, spagnolo e tedesco:
- testi dell'interfaccia: `ui/i18n.js`
- messaggi del motore (errori, richiesta password): `src-tauri/src/i18n.rs`
- descrizioni dei plug-in: campo `i18n` di ogni voce in `catalog.json` (senza traduzione si usa l'inglese)

## Aggiornamento automatico dell'app

A ogni avvio l'app controlla l'ultima Release di questo repository. Se è più nuova compare la striscia
*UPDATE NOW*: su macOS l'app scarica `Alpha-Plugin-Manager-macOS.zip`, si sostituisce e si riavvia;
su Windows scarica e avvia `Alpha-Plugin-Manager-Windows-Setup.exe` e si chiude.

Font: Michroma, Share Tech Mono, Barlow Condensed (SIL Open Font License, vedi `ui/fonts/`).
