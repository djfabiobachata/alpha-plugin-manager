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
  let lang = "en";
  let langLoaded = false;
  const busy = new Map(); // id -> {stage, downloaded, total}

  // ---------------------------------------------------------------- i18n
  const LANGS = window.I18N.langs;
  function T(key, ...args) {
    const d = window.I18N.dict;
    let s = (d[lang] && d[lang][key]) ?? d.en[key] ?? key;
    args.forEach((a, i) => (s = s.split(`{${i}}`).join(String(a))));
    return s;
  }
  const locale = () => (LANGS.find((l) => l.code === lang) || LANGS[0]).locale;
  /** catalog field in the current language (tagline / category / description) */
  const L = (p, field) => (p.i18n && p.i18n[lang] && p.i18n[lang][field]) || p[field] || "";

  function applyStaticTexts() {
    document.documentElement.lang = lang;
    $$("[data-i18n]").forEach((el) => (el.textContent = T(el.dataset.i18n)));
    $$("[data-i18n-title]").forEach((el) => (el.title = T(el.dataset.i18nTitle)));
    $("#langKeys").innerHTML = LANGS.map(
      (l) => `<button class="key ${l.code === lang ? "active" : ""}" data-lang="${l.code}" title="${l.name}"><span class="led"></span>${l.label}</button>`
    ).join("");
  }

  // ---------------------------------------------------------------- utils
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const mb = (b) => (b / 1048576).toFixed(b > 104857600 ? 0 : 1) + " MB";
  const fmtDate = (s) => {
    if (!s) return "—";
    const d = typeof s === "number" ? new Date(s * 1000) : new Date(s);
    return isNaN(d) ? "—" : d.toLocaleDateString(locale(), { day: "2-digit", month: "2-digit", year: "numeric" });
  };
  const errText = (e) => (typeof e === "string" ? e : e?.message || JSON.stringify(e));
  const up = (s) => String(s).toUpperCase();

  function log(msg, isErr = false) {
    const c = $("#console");
    const line = document.createElement("div");
    const t = new Date().toLocaleTimeString(locale(), { hour12: false });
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
    if (busy.get(p.id)) return "busy";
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

  function statusLine() {
    if (!overview || busy.size) return;
    const c = counts();
    $("#statusText").textContent = c.updates ? T("status_summary", c.all, c.installed, c.updates) : T("status_uptodate", c.all, c.installed);
  }

  // ---------------------------------------------------------------- render
  function render() {
    applyStaticTexts();
    if (!overview) return;
    const c = counts();
    $$("[data-count]").forEach((el) => (el.textContent = c[el.dataset.count]));
    $$("#filters .sel").forEach((b) => b.classList.toggle("active", b.dataset.filter === filter));

    $("#sysPlatform").textContent = overview.platform === "macos" ? "macOS" : overview.platform === "windows" ? "WINDOWS" : up(overview.platform);
    $("#sysVersion").textContent = "v" + overview.appVersion;
    $("#sysCatalog").textContent = overview.catalogOnline ? T("online") : T("offline");
    $("#sysCatalogLed").classList.toggle("on", overview.catalogOnline);

    const upd = $("#btnUpdateAll");
    upd.disabled = c.updates === 0 || busy.size > 0;
    $(".led", upd).classList.toggle("on", c.updates > 0);

    const mu = overview.managerUpdate;
    $("#managerUpdate").classList.toggle("hidden", !mu);
    if (mu) $("#managerUpdateText").textContent = T("mgr_banner", mu.version);
    $("#btnManagerUpdate").disabled = busy.size > 0;

    statusLine();

    let list = overview.plugins;
    if (filter === "installed") list = list.filter((p) => p.installed);
    if (filter === "updates") list = list.filter((p) => p.installed && p.updateAvailable);
    if (filter === "licenses") list = list.filter((p) => p.license);

    const root = $("#modules");
    if (!list.length) {
      const msg = { installed: T("empty_installed"), updates: T("empty_updates"), licenses: T("empty_licenses") }[filter] || T("empty_catalog");
      root.innerHTML = `<div class="empty">&gt; ${esc(msg)}</div>`;
      return;
    }
    root.innerHTML = list.map(moduleHtml).join("");
  }

  function moduleHtml(p) {
    const s = status(p);
    const b = busy.get(p.id);
    const latest = p.latest ? "v" + p.latest.version : "—";
    const inst = p.installed ? (p.installed.version ? "v" + p.installed.version : T("present")) : "—";

    let stateHtml, mainBtn;
    switch (s) {
      case "busy": {
        const label = { download: T("st_download"), extract: T("st_extract"), install: T("st_install"), script: T("st_install"), remove: T("st_remove") }[b.stage] || T("st_wait");
        const pct = b.total ? Math.round((b.downloaded / b.total) * 100) : null;
        const isDl = b.stage === "download" && pct != null;
        stateHtml = `<div class="state"><span class="led on blink"></span>${esc(label)}${isDl ? ` ${pct}%  ·  ${mb(b.downloaded)} / ${mb(b.total)}` : "…"}</div>
          <div class="progress ${isDl ? "" : "indeterminate"}"><i style="width:${pct ?? 0}%"></i></div>`;
        mainBtn = `<button class="key red" disabled>${T("btn_working")}</button>`;
        break;
      }
      case "update":
        stateHtml = `<div class="state"><span class="led on blink"></span>${T("update_available")}</div>`;
        mainBtn = `<button class="key red" data-act="install">${T("btn_update")}</button>`;
        break;
      case "installed":
        stateHtml = `<div class="state"><span class="led on"></span>${T("installed_uptodate")}</div>`;
        mainBtn = `<button class="key dark" data-act="details">${T("btn_installed")}</button>`;
        break;
      case "available":
        stateHtml = `<div class="state"><span class="led"></span>${T("not_installed")}${p.latest.size ? "  ·  " + mb(p.latest.size) : ""}</div>`;
        mainBtn = `<button class="key red" data-act="install">${T("btn_install")}</button>`;
        break;
      case "unsupported":
        stateHtml = `<div class="state err"><span class="led"></span>${T("unsupported")}</div>`;
        mainBtn = `<button class="key dark" disabled>${T("btn_na")}</button>`;
        break;
      default:
        stateHtml = `<div class="state err"><span class="led"></span>${esc(p.error || T("unavailable"))}</div>`;
        mainBtn = `<button class="key dark" disabled>${T("btn_na")}</button>`;
    }

    const lic = p.license && p.license.valid;
    const badge = s === "update" ? `<span class="badge">${T("badge_update")}</span>` : "";
    const img = p.image ? `<img src="${esc(p.image)}" alt="" loading="lazy" onerror="this.style.visibility='hidden'">` : `<img alt="">`;

    return `
    <section class="panel module" data-id="${esc(p.id)}">
      <i class="screw tl"></i><i class="screw tr"></i><i class="screw bl"></i><i class="screw br"></i>
      <h2 class="plate">${esc(up(L(p, "category")))}</h2>
      <div class="screen" data-act="details">${badge}${img}</div>
      <div class="name-row">
        <div class="name">${esc(up(p.name))}</div>
        <div class="formats">${(p.formats || []).map((f) => `<span class="fmt">${esc(f)}</span>`).join("")}</div>
      </div>
      <div class="tagline">${esc(L(p, "tagline"))}</div>
      <div class="lcd readout">
        <div><small>${T("latest")}</small><span>${esc(latest)}</span></div>
        <div><small>${T("installed")}</small><span class="${p.installed ? "" : "dim"}">${esc(inst)}</span></div>
      </div>
      ${stateHtml}
      <div class="actions">
        ${mainBtn}
        <button class="key" data-act="license"><span class="led ${lic ? "on" : ""}"></span>${lic ? T("btn_license") : T("btn_activate")}</button>
        <button class="key" data-act="details">${T("btn_info")}</button>
      </div>
    </section>`;
  }

  // ---------------------------------------------------------------- data
  async function refresh(force = false) {
    $("#statusText").textContent = force ? T("status_checking") : T("status_loading");
    $("#btnRefresh").disabled = true;
    try {
      overview = await invoke("get_overview", { force });
      if (!langLoaded) {
        langLoaded = true;
        const saved = overview.settings?.language;
        if (saved && LANGS.some((l) => l.code === saved)) lang = saved;
      }
      const c = counts();
      log(T("log_catalog", overview.catalogOnline ? T("online") : T("log_catalog_offline"), c.all, c.updates));
      overview.plugins.filter((p) => p.error && p.supported).forEach((p) => log(`${up(p.name)}: ${p.error}`, true));
    } catch (e) {
      log(T("log_error", errText(e)), true);
      $("#statusText").textContent = T("status_conn_error");
    } finally {
      $("#btnRefresh").disabled = false;
      render();
    }
  }

  const findPlugin = (id) => overview.plugins.find((p) => p.id === id);

  async function install(id) {
    const p = findPlugin(id);
    if (!p || busy.size) return;
    const verb = p.installed ? T("verb_update") : T("verb_install");
    busy.set(id, { stage: "download", downloaded: 0, total: p.latest?.size || 0 });
    $("#statusText").textContent = `${verb} ${up(p.name)} v${p.latest.version}…`;
    log(T("log_download", verb, up(p.name), p.latest.version));
    render();
    try {
      await invoke("install_plugin", { id });
      log(T("log_installed", up(p.name), p.latest.version));
      meter(1, "TRANSFER", "COMPLETE");
    } catch (e) {
      log(`${up(p.name)}: ${errText(e)}`, true);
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
    log(T("log_removing", up(p.name)));
    try {
      await invoke("uninstall_plugin", { id });
      log(T("log_removed", up(p.name)));
    } catch (e) {
      log(`${up(p.name)}: ${errText(e)}`, true);
    } finally {
      busy.delete(id);
      await refresh(false);
    }
  }

  async function updateManager() {
    const mu = overview?.managerUpdate;
    if (!mu || busy.size) return;
    busy.set("manager", { stage: "download", downloaded: 0, total: mu.size || 0 });
    $("#btnManagerUpdate").disabled = true;
    $("#statusText").textContent = T("log_mgr_download", mu.version);
    log(T("log_mgr_download", mu.version));
    try {
      await invoke("update_manager");
      // macOS: the app restarts by itself; Windows: the installer takes over.
    } catch (e) {
      log(errText(e), true);
      meter(0, "TRANSFER", "ERROR");
      busy.delete("manager");
      render();
    }
  }

  // progress events from Rust
  listen("install-progress", (ev) => {
    const d = ev.payload;
    const b = busy.get(d.id);
    if (!b || d.stage === "done" || d.stage === "error") return;
    b.stage = d.stage;
    if (d.stage === "download") {
      b.downloaded = d.downloaded;
      b.total = d.total || b.total;
      const f = b.total ? b.downloaded / b.total : 0;
      meter(f, "DOWNLOAD", b.total ? `${Math.round(f * 100)}%  ${mb(b.downloaded)}` : mb(b.downloaded));
    } else if (d.stage === "extract") {
      meter(1, "EXTRACT", "UNPACKING");
      log(T("log_extract"));
    } else if (d.stage === "script") {
      meter(1, "INSTALL", "SETUP");
      log(T("log_script"));
    } else if (d.stage === "install") {
      meter(1, "INSTALL", "COPYING");
      if (d.id === "manager") log(overview.platform === "macos" ? T("log_mgr_mac") : T("log_mgr_win"));
      else log(overview.platform === "macos" ? T("log_copy_mac") : T("log_copy_win"));
    }
    // update only that module, not the whole grid
    const el = document.querySelector(`.module[data-id="${CSS.escape(d.id)}"]`);
    const p = d.id !== "manager" && findPlugin(d.id);
    if (el && p) el.outerHTML = moduleHtml(p);
  });

  // ---------------------------------------------------------------- language
  async function setLanguage(code) {
    if (code === lang) return;
    lang = code;
    render();
    log(T("log_lang", (LANGS.find((l) => l.code === code) || LANGS[0]).name.toUpperCase()));
    if (overview) {
      const s = { ...overview.settings, language: code };
      overview.settings = s;
      try { await invoke("set_settings", { settings: s }); } catch (x) { log(errText(x), true); }
    }
    if (!$("#overlay").classList.contains("hidden") && reopen) reopen();
  }

  // ---------------------------------------------------------------- modal
  let reopen = null; // re-renders the open dialog after a language change
  function openModal(title, html, again) {
    reopen = again || null;
    $("#modalTitle").textContent = title;
    $("#modalBody").innerHTML = html;
    $("#overlay").classList.remove("hidden");
  }
  function closeModal() {
    reopen = null;
    $("#overlay").classList.add("hidden");
  }

  function showDetails(id) {
    const p = findPlugin(id);
    const l = p.latest;
    const files = p.installed?.paths || [];
    const st = status(p);
    openModal(up(p.name), `
      <div class="screen"><img src="${esc(p.image)}" alt=""></div>
      <p>${esc(L(p, "description"))}</p>
      <div class="lcd readout">
        <div><small>${T("latest_version")}</small><span>${l ? "v" + esc(l.version) + "  ·  " + fmtDate(l.publishedAt) : "—"}</span></div>
        <div><small>${T("installed")}</small><span>${p.installed ? (p.installed.version ? "v" + esc(p.installed.version) : T("present")) + (p.installed.managed ? "" : " " + T("manual")) : "—"}</span></div>
      </div>
      ${l && l.notes ? `<h3>${T("release_notes")}</h3><div class="lcd notes">${md(l.notes)}</div>` : ""}
      ${files.length ? `<h3>${T("installed_files")}</h3><ul class="lcd files">${files.map((f) => `<li>${esc(f)}</li>`).join("")}</ul>` : ""}
      <div class="row end">
        ${l ? `<button class="key" data-modal="github" data-url="${esc(l.pageUrl)}">${T("github_page")}</button>` : ""}
        ${files.length ? `<button class="key" data-modal="reveal" data-path="${esc(files[0])}">${overview.platform === "macos" ? T("show_finder") : T("show_files")}</button>` : ""}
        ${p.installed ? `<button class="key dark" data-modal="uninstall" data-id="${esc(p.id)}">${T("uninstall")}</button>` : ""}
        ${st === "available" || st === "update" ? `<button class="key red" data-modal="install" data-id="${esc(p.id)}">${p.installed ? T("btn_update") : T("btn_install")}</button>` : ""}
      </div>`, () => showDetails(id));
  }

  function showLicense(id, error = "", forceForm = false) {
    const p = findPlugin(id);
    const lic = p.license;
    if (lic && !error && !forceForm) {
      openModal(T("license_title", up(p.name)), `
        <div class="lcd license-key">${esc(lic.key)}</div>
        <div class="lcd readout">
          <div><small>${T("holder")}</small><span>${esc(lic.holder)}</span></div>
          <div><small>${T("email")}</small><span>${esc(lic.email)}</span></div>
          <div><small>${T("type")}</small><span>${lic.kind === "free" ? T("type_free") : esc(up(lic.kind))}</span></div>
          <div><small>${T("activated_on")}</small><span>${fmtDate(lic.issued)}</span></div>
        </div>
        <div class="state ${lic.valid ? "" : "err"}"><span class="led ${lic.valid ? "on" : ""}"></span>${lic.valid ? T("lic_valid") : T("lic_invalid")}</div>
        <div class="row end">
          <button class="key" data-modal="reveal" data-path="${esc(overview.licensesDir)}">${T("lic_folder")}</button>
          <button class="key dark" data-modal="unlicense" data-id="${esc(p.id)}">${T("remove")}</button>
          ${lic.valid ? "" : `<button class="key red" data-modal="relicense" data-id="${esc(p.id)}">${T("reactivate")}</button>`}
        </div>`, () => showLicense(id));
      return;
    }
    const keep = { h: $("#licHolder")?.value, e: $("#licEmail")?.value };
    const pr = overview.profile || {};
    openModal(T("activate_title", up(p.name)), `
      <p>${T("lic_intro")}</p>
      ${overview.licensingAvailable ? "" : `<div class="error-box">${T("lic_nokey")}</div>`}
      ${error ? `<div class="error-box">${esc(error)}</div>` : ""}
      <div class="field"><label for="licHolder">${T("full_name")}</label><input class="lcd" id="licHolder" value="${esc(keep.h ?? pr.holder ?? "")}" autocomplete="name"></div>
      <div class="field"><label for="licEmail">${T("email")}</label><input class="lcd" id="licEmail" type="email" value="${esc(keep.e ?? pr.email ?? "")}" autocomplete="email"></div>
      <div class="row end">
        <button class="key" data-modal="close">${T("cancel")}</button>
        <button class="key red" data-modal="activate" data-id="${esc(p.id)}" ${overview.licensingAvailable ? "" : "disabled"}>${T("activate_license")}</button>
      </div>`, () => showLicense(id, error, true));
    setTimeout(() => ($("#licHolder").value ? $("#licEmail") : $("#licHolder"))?.focus(), 30);
  }

  async function activate(id) {
    const holder = $("#licHolder").value, email = $("#licEmail").value;
    try {
      const lic = await invoke("activate_license", { id, holder, email });
      const p = findPlugin(id);
      p.license = lic;
      overview.profile = { holder: holder.trim(), email: email.trim().toLowerCase() };
      log(T("log_lic_activated", up(p.name), lic.key));
      render();
      showLicense(id);
    } catch (e) {
      showLicense(id, errText(e));
    }
  }

  function showSettings() {
    const s = overview.settings;
    const mac = overview.platform === "macos";
    openModal(T("setup"), `
      <h3>${T("language")}</h3>
      <div class="lang-keys modal-lang">${LANGS.map((l) => `<button class="key ${l.code === lang ? "active" : ""}" data-modal="lang" data-code="${l.code}"><span class="led"></span>${l.name.toUpperCase()}</button>`).join("")}</div>
      <div class="toggle ${s.installApps ? "on" : ""}" data-modal="toggle-apps">
        <span class="switch"></span>
        <span class="txt">${T("apps_title")}<small>${esc(T("apps_desc", mac ? "/Applications/Alpha Audio" : "C:\\Program Files\\Alpha Audio"))}</small></span>
      </div>
      <h3>${T("where_title")}</h3>
      <ul class="lcd files">
        ${mac
          ? "<li>VST3 → /Library/Audio/Plug-Ins/VST3</li><li>CLAP → /Library/Audio/Plug-Ins/CLAP</li><li>AU → /Library/Audio/Plug-Ins/Components</li><li>APP → /Applications/Alpha Audio</li>"
          : "<li>VST3 → C:\\Program Files\\Common Files\\VST3</li><li>CLAP → C:\\Program Files\\Common Files\\CLAP</li><li>APP → C:\\Program Files\\Alpha Audio</li>"}
        <li>${T("licenses")} → ${esc(overview.licensesDir)}</li>
      </ul>
      <p class="hint">${mac ? T("where_hint_mac") : T("where_hint_win")}</p>
      <div class="row end"><button class="key" data-modal="reveal" data-path="${esc(overview.licensesDir)}">${T("lic_folder")}</button><button class="key red" data-modal="close">${T("done")}</button></div>`, showSettings);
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
      case "lang": return setLanguage(el.dataset.code);
      case "unlicense":
        await invoke("remove_license", { id }).catch((x) => log(errText(x), true));
        findPlugin(id).license = null;
        log(T("log_lic_removed", up(findPlugin(id).name)));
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
  $("#langKeys").addEventListener("click", (e) => {
    const b = e.target.closest("[data-lang]");
    if (b) setLanguage(b.dataset.lang);
  });
  $("#btnRefresh").addEventListener("click", () => refresh(true));
  $("#btnSettings").addEventListener("click", () => overview && showSettings());
  $("#btnUpdateAll").addEventListener("click", updateAll);
  $("#btnManagerUpdate").addEventListener("click", updateManager);
  document.addEventListener("contextmenu", (e) => { if (TAURI && !e.target.matches("input")) e.preventDefault(); });

  // ---------------------------------------------------------------- boot
  (async () => {
    applyStaticTexts();
    meter(0);
    log(T("log_online"));
    await refresh(false);
  })();

  // ================================================================ browser preview mock
  // Used only when the page is opened outside the app (design preview).
  function mockInvoke(cmd, args) {
    const wait = (ms) => new Promise((r) => setTimeout(r, ms));
    const q = new URLSearchParams(location.search);
    const M = (window.__MOCK__ ||= {
      appVersion: "1.1.0", platform: "macos", catalogOnline: true,
      managerUpdate: q.get("mgr") ? { version: "1.2.0", size: 7340032, pageUrl: "#" } : null,
      profile: { holder: "", email: "" }, settings: { installApps: true, language: q.get("lang") || "en" }, licensingAvailable: true,
      licensesDir: "/Users/fabio/Library/Application Support/Alpha Audio/Licenses",
      plugins: [
        { id: "alpha-d-nox", name: "Alpha D-NOX", tagline: "Neural voice denoiser / music restorer", category: "Audio restoration", description: "Neural noise reduction for voice (DeepFilterNet3) and restoration of old music recordings.", image: "img/alpha-d-nox.jpg", formats: ["VST3", "AU"], supported: true,
          i18n: { it: { category: "Restauro audio", tagline: "Denoiser neurale per voce / restauro musicale", description: "Riduttore di rumore neurale per la voce." }, es: { category: "Restauración de audio", tagline: "Reductor de ruido neuronal para voz / restaurador musical", description: "Reducción de ruido neuronal para voz." }, de: { category: "Audio-Restaurierung", tagline: "Neuronaler Stimm-Denoiser / Musik-Restaurierung", description: "Neuronale Rauschunterdrückung für Stimmen." } },
          latest: { version: "1.2.0", publishedAt: "2026-11-28T16:15:12Z", pageUrl: "https://github.com/djfabiobachata/alpha-d-nox/releases/tag/v1.2.0", assetUrl: "x", size: 68087443, notes: "**Alpha D-NOX** - neural voice denoiser" },
          installed: { version: "1.1.0", managed: true, paths: ["/Library/Audio/Plug-Ins/VST3/Alpha D-NOX.vst3"] }, updateAvailable: true,
          license: { holder: "Fabio Bachata", email: "fabio@example.com", kind: "free", issued: 1764345600, key: "ALPHA-7F3A-19C2-B04E-D581", valid: true } },
        { id: "alpha-d-verx", name: "Alpha D-VERX", tagline: "Spectral de-reverb processor", category: "Audio restoration", description: "Real-time spectral de-reverb for dialogue and sung vocals.", image: "img/alpha-d-verx.jpg", formats: ["VST3", "AU", "APP"], supported: true,
          i18n: { it: { category: "Restauro audio", tagline: "De-riverbero spettrale" }, es: { category: "Restauración de audio", tagline: "Procesador espectral de des-reverberación" }, de: { category: "Audio-Restaurierung", tagline: "Spektraler De-Reverb-Prozessor" } },
          latest: { version: "1.1.0", publishedAt: "2026-11-18T22:56:59Z", pageUrl: "#", assetUrl: "x", size: 10817461, notes: "" }, installed: null, updateAvailable: false, license: null },
        { id: "alpha-monster", name: "Alpha Monster", tagline: "Reference mixing & mastering", category: "Mixing & mastering", description: "Mixing and mastering from a reference track.", image: "img/alpha-monster.jpg", formats: ["VST3", "AU", "APP"], supported: true,
          i18n: { it: { category: "Mix e mastering", tagline: "Mix e mastering da un brano di riferimento" }, es: { category: "Mezcla y masterización", tagline: "Mezcla y masterización por referencia" }, de: { category: "Mixing & Mastering", tagline: "Mixing & Mastering nach Referenz" } },
          latest: { version: "1.1.0", publishedAt: "2026-11-19T19:12:46Z", pageUrl: "#", assetUrl: "x", size: 71226181, notes: "" },
          installed: null, updateAvailable: false, license: null },
      ],
    });
    switch (cmd) {
      case "get_overview": return wait(150).then(() => JSON.parse(JSON.stringify(M)));
      case "activate_license": return wait(150).then(() => ({ holder: args.holder, email: args.email, kind: "free", issued: Date.now() / 1000, key: "ALPHA-2C9D-77E1-0A4B-93F6", valid: true }));
      default: return wait(300).then(() => null);
    }
  }
})();
