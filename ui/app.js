/* Alpha Plugin Manager — UI logic (no framework, no build step). */
(() => {
  "use strict";

  const TAURI = window.__TAURI__;
  const invoke = TAURI ? TAURI.core.invoke : mockInvoke;
  const listen = TAURI ? TAURI.event.listen : async () => () => {};

  const $ = (s, el = document) => el.querySelector(s);
  const $$ = (s, el = document) => [...el.querySelectorAll(s)];

  let overview = null;
  let filter = "all";
  const busy = new Map(); // id -> {stage, downloaded, total}

  // ---------------------------------------------------------------- utils
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const mb = (b) => (b / 1048576).toFixed(b > 104857600 ? 0 : 1) + " MB";
  const fmtDate = (s) => {
    if (!s) return "—";
    const d = typeof s === "number" ? new Date(s * 1000) : new Date(s);
    return isNaN(d) ? "—" : d.toLocaleDateString("it-IT", { day: "2-digit", month: "2-digit", year: "numeric" });
  };
  const errText = (e) => (typeof e === "string" ? e : e?.message || JSON.stringify(e));

  function log(msg, isErr = false) {
    const c = $("#console");
    const line = document.createElement("div");
    const t = new Date().toLocaleTimeString("it-IT", { hour12: false });
    line.textContent = `${t}  ${msg}`;
    if (isErr) line.className = "err";
    c.appendChild(line);
    while (c.children.length > 5) c.firstChild.remove();
  }

  // LED meter in the bottom rack
  const SEGS = 24;
  $("#meter").innerHTML = "<i></i>".repeat(SEGS);
  function meter(frac, label, value) {
    const n = frac == null ? 0 : Math.round(Math.max(0, Math.min(1, frac)) * SEGS);
    $$("#meter i").forEach((el, i) => {
      el.classList.toggle("on", i < n);
      el.classList.toggle("hot", i < n && i >= SEGS - 3);
    });
    $("#meterLabel").textContent = label || "TRANSFER";
    $("#meterValue").textContent = value || "IDLE";
  }

  // minimal markdown for release notes
  function md(src) {
    const lines = esc(src).split(/\r?\n/);
    let html = "", inList = false;
    const inline = (t) =>
      t.replace(/`([^`]+)`/g, "<code>$1</code>")
        .replace(/\*\*([^*]+)\*\*/g, "<b>$1</b>")
        .replace(/\[([^\]]+)\]\((https?:[^)\s]+)\)/g, '<a data-url="$2">$1</a>');
    for (const raw of lines) {
      const l = raw.trim();
      if (/^[-*] /.test(l)) {
        if (!inList) { html += "<ul>"; inList = true; }
        html += `<li>${inline(l.slice(2))}</li>`;
        continue;
      }
      if (inList) { html += "</ul>"; inList = false; }
      if (!l || l.startsWith("&lt;a id=") || l.startsWith("```")) continue;
      const h = l.match(/^#{1,6}\s+(.*)/);
      html += h ? `<h4>${inline(h[1])}</h4>` : `<div>${inline(l)}</div>`;
    }
    if (inList) html += "</ul>";
    return html;
  }

  // ---------------------------------------------------------------- state helpers
  function status(p) {
    const b = busy.get(p.id);
    if (b) return "busy";
    if (!p.supported) return "unsupported";
    if (p.installed && p.updateAvailable) return "update";
    if (p.installed) return "installed";
    if (p.latest && p.latest.assetUrl) return "available";
    return "unavailable";
  }

  function counts() {
    const ps = overview?.plugins || [];
    return {
      all: ps.length,
      installed: ps.filter((p) => p.installed).length,
      updates: ps.filter((p) => p.installed && p.updateAvailable).length,
      licenses: ps.filter((p) => p.license && p.license.valid).length,
    };
  }

  // ---------------------------------------------------------------- render
  function render() {
    if (!overview) return;
    const c = counts();
    $$("[data-count]").forEach((el) => (el.textContent = c[el.dataset.count]));
    $$("#filters .sel").forEach((b) => b.classList.toggle("active", b.dataset.filter === filter));

    $("#sysPlatform").textContent = overview.platform === "macos" ? "macOS" : overview.platform === "windows" ? "WINDOWS" : overview.platform.toUpperCase();
    $("#sysVersion").textContent = "v" + overview.appVersion;
    $("#sysCatalog").textContent = overview.catalogOnline ? "ONLINE" : "OFFLINE";
    $("#sysCatalogLed").classList.toggle("on", overview.catalogOnline);

    const upd = $("#btnUpdateAll");
    upd.disabled = c.updates === 0 || busy.size > 0;
    $(".led", upd).classList.toggle("on", c.updates > 0);

    const mu = overview.managerUpdate;
    $("#managerUpdate").classList.toggle("hidden", !mu);
    if (mu) $("#managerUpdateText").textContent = `NUOVA VERSIONE DI ALPHA PLUGIN MANAGER: v${mu.version}`;

    if (busy.size === 0) {
      const st = c.updates ? `${c.all} PLUG-IN  ·  ${c.installed} INSTALLATI  ·  ${c.updates} DA AGGIORNARE` : `${c.all} PLUG-IN  ·  ${c.installed} INSTALLATI  ·  TUTTO AGGIORNATO`;
      $("#statusText").textContent = st;
    }

    let list = overview.plugins;
    if (filter === "installed") list = list.filter((p) => p.installed);
    if (filter === "updates") list = list.filter((p) => p.installed && p.updateAvailable);
    if (filter === "licenses") list = list.filter((p) => p.license);

    const root = $("#modules");
    if (!list.length) {
      const msg = { installed: "NESSUN PLUG-IN INSTALLATO", updates: "NESSUN AGGIORNAMENTO: TUTTO È ALLA ULTIMA VERSIONE", licenses: "NESSUNA LICENZA ATTIVATA" }[filter] || "CATALOGO VUOTO";
      root.innerHTML = `<div class="empty">&gt; ${msg}</div>`;
      return;
    }
    root.innerHTML = list.map(moduleHtml).join("");
  }

  function moduleHtml(p) {
    const s = status(p);
    const b = busy.get(p.id);
    const latest = p.latest ? "v" + p.latest.version : "—";
    const inst = p.installed ? (p.installed.version ? "v" + p.installed.version : "PRESENTE") : "—";

    let stateHtml, mainBtn;
    switch (s) {
      case "busy": {
        const label = { download: "DOWNLOAD", extract: "ESTRAZIONE", install: "INSTALLAZIONE", remove: "RIMOZIONE" }[b.stage] || "ATTENDI";
        const pct = b.total ? Math.round((b.downloaded / b.total) * 100) : null;
        stateHtml = `<div class="state"><span class="led on blink"></span>${label}${pct != null && b.stage === "download" ? ` ${pct}%  ·  ${mb(b.downloaded)} / ${mb(b.total)}` : "…"}</div>
          <div class="progress ${pct == null || b.stage !== "download" ? "indeterminate" : ""}"><i style="width:${pct ?? 0}%"></i></div>`;
        mainBtn = `<button class="key red" disabled>IN CORSO…</button>`;
        break;
      }
      case "update":
        stateHtml = `<div class="state"><span class="led on blink"></span>AGGIORNAMENTO DISPONIBILE</div>`;
        mainBtn = `<button class="key red" data-act="install">AGGIORNA</button>`;
        break;
      case "installed":
        stateHtml = `<div class="state"><span class="led on"></span>INSTALLATO E AGGIORNATO</div>`;
        mainBtn = `<button class="key dark" data-act="details">INSTALLATO ✓</button>`;
        break;
      case "available":
        stateHtml = `<div class="state"><span class="led"></span>NON INSTALLATO${p.latest.size ? "  ·  " + mb(p.latest.size) : ""}</div>`;
        mainBtn = `<button class="key red" data-act="install">INSTALLA</button>`;
        break;
      case "unsupported":
        stateHtml = `<div class="state err"><span class="led"></span>Non disponibile per questo sistema.</div>`;
        mainBtn = `<button class="key dark" disabled>N/D</button>`;
        break;
      default:
        stateHtml = `<div class="state err"><span class="led"></span>${esc(p.error || "Non disponibile al momento.")}</div>`;
        mainBtn = `<button class="key dark" disabled>N/D</button>`;
    }

    const lic = p.license && p.license.valid;
    const badge = s === "update" ? `<span class="badge">UPDATE</span>` : "";
    const img = p.image ? `<img src="${esc(p.image)}" alt="" loading="lazy" onerror="this.style.visibility='hidden'">` : `<img alt="">`;

    return `
    <section class="panel module" data-id="${esc(p.id)}">
      <i class="screw tl"></i><i class="screw tr"></i><i class="screw bl"></i><i class="screw br"></i>
      <h2 class="plate"><span>${esc(p.name.toUpperCase())}</span><span class="cat">${esc((p.category || "").toUpperCase())}</span></h2>
      <div class="screen" data-act="details">${badge}${img}</div>
      <div class="name-row">
        <div class="name">${esc(p.name.toUpperCase())}</div>
        <div class="formats">${(p.formats || []).map((f) => `<span class="fmt">${esc(f)}</span>`).join("")}</div>
      </div>
      <div class="tagline">${esc(p.tagline)}</div>
      <div class="lcd readout">
        <div><small>ULTIMA</small><span>${esc(latest)}</span></div>
        <div><small>INSTALLATA</small><span class="${p.installed ? "" : "dim"}">${esc(inst)}</span></div>
      </div>
      ${stateHtml}
      <div class="actions">
        ${mainBtn}
        <button class="key" data-act="license"><span class="led ${lic ? "on" : ""}"></span>${lic ? "LICENZA" : "ATTIVA"}</button>
        <button class="key" data-act="details">INFO</button>
      </div>
    </section>`;
  }

  // ---------------------------------------------------------------- data
  async function refresh(force = false) {
    $("#statusText").textContent = force ? "CONTROLLO AGGIORNAMENTI SU GITHUB…" : "CARICAMENTO CATALOGO…";
    $("#btnRefresh").disabled = true;
    try {
      overview = await invoke("get_overview", { force });
      const c = counts();
      log(`CATALOGO ${overview.catalogOnline ? "ONLINE" : "OFFLINE (COPIA INTERNA)"}: ${c.all} PLUG-IN, ${c.updates} AGGIORNAMENTI`);
      overview.plugins.filter((p) => p.error && p.supported).forEach((p) => log(`${p.name.toUpperCase()}: ${p.error}`, true));
    } catch (e) {
      log("ERRORE: " + errText(e), true);
      $("#statusText").textContent = "ERRORE DI CONNESSIONE";
    } finally {
      $("#btnRefresh").disabled = false;
      render();
    }
  }

  const findPlugin = (id) => overview.plugins.find((p) => p.id === id);

  async function install(id) {
    const p = findPlugin(id);
    if (!p || busy.size) return;
    const verb = p.installed ? "AGGIORNAMENTO" : "INSTALLAZIONE";
    busy.set(id, { stage: "download", downloaded: 0, total: p.latest?.size || 0 });
    $("#statusText").textContent = `${verb} ${p.name.toUpperCase()} v${p.latest.version}…`;
    log(`${verb} ${p.name.toUpperCase()} v${p.latest.version}: DOWNLOAD DA GITHUB`);
    render();
    try {
      await invoke("install_plugin", { id });
      log(`${p.name.toUpperCase()} v${p.latest.version} INSTALLATO. RIAVVIA O RISCANSIONA I PLUG-IN NELLA DAW.`);
      meter(1, "TRANSFER", "COMPLETE");
    } catch (e) {
      log(`${p.name.toUpperCase()}: ${errText(e)}`, true);
      meter(0, "TRANSFER", "ERROR");
    } finally {
      busy.delete(id);
      await refresh(false);
    }
  }

  async function updateAll() {
    const ids = overview.plugins.filter((p) => p.installed && p.updateAvailable).map((p) => p.id);
    for (const id of ids) await install(id);
  }

  async function uninstall(id) {
    const p = findPlugin(id);
    if (!p || busy.size) return;
    closeModal();
    busy.set(id, { stage: "remove" });
    render();
    log(`RIMOZIONE ${p.name.toUpperCase()}…`);
    try {
      await invoke("uninstall_plugin", { id });
      log(`${p.name.toUpperCase()} DISINSTALLATO.`);
    } catch (e) {
      log(`${p.name.toUpperCase()}: ${errText(e)}`, true);
    } finally {
      busy.delete(id);
      await refresh(false);
    }
  }

  // progress events from Rust
  listen("install-progress", (ev) => {
    const d = ev.payload;
    const b = busy.get(d.id);
    if (!b) return;
    if (d.stage === "done" || d.stage === "error") return;
    b.stage = d.stage;
    if (d.stage === "download") {
      b.downloaded = d.downloaded;
      b.total = d.total || b.total;
      const f = b.total ? b.downloaded / b.total : 0;
      meter(f, "DOWNLOAD", b.total ? `${Math.round(f * 100)}%  ${mb(b.downloaded)}` : mb(b.downloaded));
    } else if (d.stage === "extract") {
      meter(1, "EXTRACT", "UNPACKING");
      log("ESTRAZIONE PACCHETTO…");
    } else if (d.stage === "install") {
      meter(1, "INSTALL", "COPYING");
      log(overview.platform === "macos" ? "COPIA NEI PLUG-IN DI SISTEMA: INSERISCI LA PASSWORD DEL MAC" : "COPIA NEI PLUG-IN DI SISTEMA: CONFERMA L'AUTORIZZAZIONE DI WINDOWS");
    }
    // update only the module, not the whole grid
    const el = document.querySelector(`.module[data-id="${CSS.escape(d.id)}"]`);
    const p = findPlugin(d.id);
    if (el && p) el.outerHTML = moduleHtml(p);
  });

  // ---------------------------------------------------------------- modal
  function openModal(title, html) {
    $("#modalTitle").textContent = title;
    $("#modalBody").innerHTML = html;
    $("#overlay").classList.remove("hidden");
  }
  function closeModal() {
    $("#overlay").classList.add("hidden");
  }

  function showDetails(id) {
    const p = findPlugin(id);
    const l = p.latest;
    const files = p.installed?.paths || [];
    openModal(p.name.toUpperCase(), `
      <div class="screen"><img src="${esc(p.image)}" alt=""></div>
      <p>${esc(p.description)}</p>
      <div class="lcd readout">
        <div><small>ULTIMA VERSIONE</small><span>${l ? "v" + esc(l.version) + "  ·  " + fmtDate(l.publishedAt) : "—"}</span></div>
        <div><small>INSTALLATA</small><span>${p.installed ? (p.installed.version ? "v" + esc(p.installed.version) : "PRESENTE") + (p.installed.managed ? "" : " (MANUALE)") : "—"}</span></div>
      </div>
      ${l && l.notes ? `<h3>NOTE DI RILASCIO</h3><div class="lcd notes">${md(l.notes)}</div>` : ""}
      ${files.length ? `<h3>FILE INSTALLATI</h3><ul class="lcd files">${files.map((f) => `<li>${esc(f)}</li>`).join("")}</ul>` : ""}
      <div class="row end">
        ${l ? `<button class="key" data-modal="github" data-url="${esc(l.pageUrl)}">PAGINA GITHUB</button>` : ""}
        ${files.length ? `<button class="key" data-modal="reveal" data-path="${esc(files[0])}">${overview.platform === "macos" ? "MOSTRA NEL FINDER" : "MOSTRA FILE"}</button>` : ""}
        ${p.installed ? `<button class="key dark" data-modal="uninstall" data-id="${esc(p.id)}">DISINSTALLA</button>` : ""}
        ${status(p) === "available" || status(p) === "update" ? `<button class="key red" data-modal="install" data-id="${esc(p.id)}">${p.installed ? "AGGIORNA" : "INSTALLA"}</button>` : ""}
      </div>`);
  }

  function showLicense(id, error = "", forceForm = false) {
    const p = findPlugin(id);
    const lic = p.license;
    if (lic && !error && !forceForm) {
      openModal(`LICENZA ${p.name.toUpperCase()}`, `
        <div class="lcd license-key">${esc(lic.key)}</div>
        <div class="lcd readout">
          <div><small>INTESTATARIO</small><span>${esc(lic.holder)}</span></div>
          <div><small>EMAIL</small><span>${esc(lic.email)}</span></div>
          <div><small>TIPO</small><span>${lic.kind === "free" ? "GRATUITA" : esc(lic.kind.toUpperCase())}</span></div>
          <div><small>ATTIVATA IL</small><span>${fmtDate(lic.issued)}</span></div>
        </div>
        <div class="state ${lic.valid ? "" : "err"}"><span class="led ${lic.valid ? "on" : ""}"></span>${lic.valid ? "LICENZA VALIDA, FIRMATA DIGITALMENTE" : "Firma non valida: riattiva la licenza."}</div>
        <div class="row end">
          <button class="key" data-modal="reveal" data-path="${esc(overview.licensesDir)}">CARTELLA LICENZE</button>
          <button class="key dark" data-modal="unlicense" data-id="${esc(p.id)}">RIMUOVI</button>
          ${lic.valid ? "" : `<button class="key red" data-modal="relicense" data-id="${esc(p.id)}">RIATTIVA</button>`}
        </div>`);
      return;
    }
    const pr = overview.profile || {};
    openModal(`ATTIVA ${p.name.toUpperCase()}`, `
      <p>Per ora tutte le licenze Alpha Audio sono <b>gratuite</b>. Inserisci nome ed email: la licenza viene creata e firmata subito, senza bisogno di internet.</p>
      ${overview.licensingAvailable ? "" : `<div class="error-box">Questa build dell'app non ha la chiave per firmare le licenze. Usa la versione scaricata dalla pagina Releases.</div>`}
      ${error ? `<div class="error-box">${esc(error)}</div>` : ""}
      <div class="field"><label for="licHolder">NOME E COGNOME</label><input class="lcd" id="licHolder" value="${esc(pr.holder || "")}" autocomplete="name"></div>
      <div class="field"><label for="licEmail">EMAIL</label><input class="lcd" id="licEmail" type="email" value="${esc(pr.email || "")}" autocomplete="email"></div>
      <div class="row end">
        <button class="key" data-modal="close">ANNULLA</button>
        <button class="key red" data-modal="activate" data-id="${esc(p.id)}" ${overview.licensingAvailable ? "" : "disabled"}>ATTIVA LICENZA</button>
      </div>`);
    setTimeout(() => (pr.holder ? $("#licEmail") : $("#licHolder"))?.focus(), 30);
  }

  async function activate(id) {
    const holder = $("#licHolder").value, email = $("#licEmail").value;
    try {
      const lic = await invoke("activate_license", { id, holder, email });
      const p = findPlugin(id);
      p.license = lic;
      overview.profile = { holder: holder.trim(), email: email.trim().toLowerCase() };
      log(`LICENZA ${p.name.toUpperCase()} ATTIVATA: ${lic.key}`);
      render();
      showLicense(id);
    } catch (e) {
      showLicense(id, errText(e));
      $("#licHolder").value = holder;
      $("#licEmail").value = email;
    }
  }

  function showSettings() {
    const s = overview.settings;
    openModal("SETUP", `
      <div class="toggle ${s.installApps ? "on" : ""}" data-modal="toggle-apps">
        <span class="switch"></span>
        <span class="txt">INSTALLA ANCHE LE APP STANDALONE<small>Oltre ai plug-in VST3/AU installa le versioni app (es. Alpha Monster Mix, D-VERX standalone) in ${overview.platform === "macos" ? "/Applications/Alpha Audio" : "C:\\Program Files\\Alpha Audio"}.</small></span>
      </div>
      <h3>DOVE VENGONO INSTALLATI</h3>
      <ul class="lcd files">
        ${overview.platform === "macos"
          ? "<li>VST3 → /Library/Audio/Plug-Ins/VST3</li><li>AU → /Library/Audio/Plug-Ins/Components</li><li>APP → /Applications/Alpha Audio</li>"
          : "<li>VST3 → C:\\Program Files\\Common Files\\VST3</li><li>APP → C:\\Program Files\\Alpha Audio</li>"}
        <li>LICENZE → ${esc(overview.licensesDir)}</li>
      </ul>
      <p class="hint">Le cartelle di sistema sono quelle che leggono tutte le DAW, compresi FL Studio e DaVinci Resolve. Per scriverci ${overview.platform === "macos" ? "macOS chiede la password del Mac" : "Windows chiede l'autorizzazione di amministratore"} a ogni installazione.</p>
      <div class="row end"><button class="key" data-modal="reveal" data-path="${esc(overview.licensesDir)}">CARTELLA LICENZE</button><button class="key red" data-modal="close">FATTO</button></div>`);
  }

  // ---------------------------------------------------------------- events
  $("#modules").addEventListener("click", (e) => {
    const el = e.target.closest("[data-act]");
    if (!el || el.disabled) return;
    const id = e.target.closest(".module")?.dataset.id;
    if (!id) return;
    ({ install: () => install(id), details: () => showDetails(id), license: () => showLicense(id) })[el.dataset.act]?.();
  });

  $("#modalBody").addEventListener("click", async (e) => {
    const a = e.target.closest("a[data-url]");
    if (a) return invoke("open_url", { url: a.dataset.url }).catch((x) => log(errText(x), true));
    const el = e.target.closest("[data-modal]");
    if (!el || el.disabled) return;
    const { id, url, path } = el.dataset;
    switch (el.dataset.modal) {
      case "close": return closeModal();
      case "install": closeModal(); return install(id);
      case "uninstall": return uninstall(id);
      case "github": return invoke("open_url", { url }).catch((x) => log(errText(x), true));
      case "reveal": return invoke("reveal_path", { path }).catch((x) => log(errText(x), true));
      case "activate": return activate(id);
      case "relicense": return showLicense(id, "", true);
      case "unlicense":
        await invoke("remove_license", { id }).catch((x) => log(errText(x), true));
        findPlugin(id).license = null;
        log(`LICENZA ${findPlugin(id).name.toUpperCase()} RIMOSSA`);
        closeModal(); return render();
      case "toggle-apps": {
        const s = { ...overview.settings, installApps: !overview.settings.installApps };
        try {
          await invoke("set_settings", { settings: s });
          overview.settings = s;
          el.classList.toggle("on", s.installApps);
        } catch (x) { log(errText(x), true); }
        return;
      }
    }
  });
  $("#modalBody").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && e.target.matches("#licHolder, #licEmail")) $('[data-modal="activate"]')?.click();
  });

  $("#modalClose").addEventListener("click", closeModal);
  $("#overlay").addEventListener("click", (e) => e.target.id === "overlay" && closeModal());
  document.addEventListener("keydown", (e) => e.key === "Escape" && closeModal());

  $("#filters").addEventListener("click", (e) => {
    const b = e.target.closest(".sel");
    if (!b) return;
    filter = b.dataset.filter;
    render();
  });
  $("#btnRefresh").addEventListener("click", () => refresh(true));
  $("#btnSettings").addEventListener("click", () => overview && showSettings());
  $("#btnUpdateAll").addEventListener("click", updateAll);
  $("#btnManagerUpdate").addEventListener("click", () => {
    const u = overview?.managerUpdate;
    if (u) invoke("open_url", { url: u.assetUrl || u.pageUrl }).catch((x) => log(errText(x), true));
  });
  document.addEventListener("contextmenu", (e) => { if (TAURI && !e.target.matches("input")) e.preventDefault(); });

  // ---------------------------------------------------------------- boot
  log("ALPHA PLUGIN MANAGER ONLINE");
  meter(0);
  refresh(false);

  // ================================================================ browser preview mock
  // Used only when the page is opened outside the app (design preview).
  function mockInvoke(cmd, args) {
    const wait = (ms) => new Promise((r) => setTimeout(r, ms));
    const M = (window.__MOCK__ ||= {
      appVersion: "1.0.0", platform: "macos", catalogOnline: true, managerUpdate: null,
      profile: { holder: "", email: "" }, settings: { installApps: true }, licensingAvailable: true,
      licensesDir: "/Users/fabio/Library/Application Support/Alpha Audio/Licenses",
      plugins: [
        { id: "alpha-d-nox", name: "Alpha D-NOX", tagline: "Neural voice denoiser / music restorer", category: "Restauro audio", description: "Riduttore di rumore neurale per la voce (DeepFilterNet3) e restauro di vecchie registrazioni musicali.", image: "img/alpha-d-nox.jpg", formats: ["VST3", "AU"], supported: true,
          latest: { version: "1.2.0", publishedAt: "2026-11-28T16:15:12Z", pageUrl: "https://github.com/djfabiobachata/alpha-d-nox/releases/tag/v1.2.0", assetUrl: "x", size: 68087443, notes: "**Alpha D-NOX** - neural voice denoiser\n\n🇮🇹 **Installazione**\n- **macOS**: doppio clic su `install-macos.command`\n- **Windows**: copia `Alpha D-NOX.vst3`" },
          installed: { version: "1.1.0", managed: true, paths: ["/Library/Audio/Plug-Ins/VST3/Alpha D-NOX.vst3", "/Library/Audio/Plug-Ins/Components/Alpha D-NOX.component"] }, updateAvailable: true,
          license: { holder: "Fabio Bachata", email: "fabio@example.com", kind: "free", issued: 1764345600, key: "ALPHA-7F3A-19C2-B04E-D581", valid: true } },
        { id: "alpha-d-verx", name: "Alpha D-VERX", tagline: "Spectral de-reverb processor", category: "Restauro audio", description: "De-riverbero spettrale in tempo reale per dialoghi e voci cantate.", image: "img/alpha-d-verx.jpg", formats: ["VST3", "AU", "APP"], supported: true,
          latest: { version: "1.1.0", publishedAt: "2026-11-18T22:56:59Z", pageUrl: "https://github.com/djfabiobachata/alpha-d-verx", assetUrl: "x", size: 10817461, notes: "" }, installed: null, updateAvailable: false, license: null },
        { id: "alpha-monster", name: "Alpha Monster", tagline: "Reference mixing & mastering", category: "Mix e mastering", description: "Mix e mastering a partire da un brano di riferimento.", image: "img/alpha-monster.jpg", formats: ["VST3", "AU", "APP"], supported: true,
          latest: { version: "1.1.0", publishedAt: "2026-11-19T19:12:46Z", pageUrl: "https://github.com/djfabiobachata/Alpha-Monster", assetUrl: "x", size: 71226181, notes: "" },
          installed: null, updateAvailable: false, license: null },
      ],
    });
    switch (cmd) {
      case "get_overview": return wait(250).then(() => JSON.parse(JSON.stringify(M)));
      case "activate_license": return wait(150).then(() => ({ holder: args.holder, email: args.email, kind: "free", issued: Date.now() / 1000, key: "ALPHA-2C9D-77E1-0A4B-93F6", valid: true }));
      default: return wait(300).then(() => null);
    }
  }
})();
