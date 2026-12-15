(function () {
  "use strict";
  var $ = function (s, r) { return (r || document).querySelector(s); };
  var $$ = function (s, r) { return Array.prototype.slice.call((r || document).querySelectorAll(s)); };
  function send() { try { window.ipc.postMessage(Array.prototype.join.call(arguments, "\t")); } catch (e) {} }

  // ---- Navigation ----
  var navBtns = $$("[data-nav]");
  var panels = $$(".view-panel");
  var titleEl = $("#active-view-title");
  navBtns.forEach(function (btn) {
    btn.addEventListener("click", function () {
      var target = btn.getAttribute("data-nav");
      navBtns.forEach(function (b) { b.classList.remove("is-active"); });
      btn.classList.add("is-active");
      panels.forEach(function (p) { p.classList.toggle("is-active", p.id === "view-" + target); });
      if (titleEl) titleEl.textContent = btn.textContent.trim();
    });
  });

  // ---- Theme ----
  var themeBtn = $("#theme-toggle-btn");
  var themeLabel = $("#theme-status-label");
  function setTheme(dark) {
    document.documentElement.classList.toggle("dark", dark);
    if (themeBtn) themeBtn.setAttribute("aria-pressed", String(dark));
    if (themeLabel) themeLabel.textContent = dark ? "Dark" : "Light";
  }
  if (themeBtn) {
    themeBtn.addEventListener("click", function () {
      var dark = !document.documentElement.classList.contains("dark");
      setTheme(dark);
      send("theme", dark ? "dark" : "light");
    });
  }

  // ---- Toast (with optional "Restart app" button) ----
  var toastEl = $("#toast"), toastTimer = null;
  function toast(text, isErr, restart) {
    if (!toastEl) return;
    toastEl.innerHTML = "";
    var span = document.createElement("span");
    span.textContent = text;
    toastEl.appendChild(span);
    if (restart) {
      var b = document.createElement("button");
      b.type = "button";
      b.className = "btn btn-primary toast-btn";
      b.textContent = "Restart app";
      b.addEventListener("click", function () { b.disabled = true; send("restart"); });
      toastEl.appendChild(b);
    }
    toastEl.classList.toggle("is-error", !!isErr);
    toastEl.classList.toggle("has-action", !!restart);
    toastEl.classList.add("is-on");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { toastEl.classList.remove("is-on"); }, restart ? 9000 : (isErr ? 5000 : 2600));
  }

  // ---- Settings controls ----
  function setDebug(on) { document.body.classList.toggle("debug", !!on); }

  $$('.toggle-switch[data-control="ToggleSwitch"]').forEach(function (el) {
    el.addEventListener("click", function () {
      var next = el.getAttribute("aria-checked") !== "true";
      el.setAttribute("aria-checked", String(next));
      el.setAttribute("data-value", String(next));
      if (el.getAttribute("data-key") === "debug") setDebug(next);
      if (el.getAttribute("data-key") === "enabled") syncSecurity();
      send("set", el.getAttribute("data-section"), el.getAttribute("data-key"), String(next));
    });
  });

  function closeMenus(except) {
    $$(".context-wrap.is-open").forEach(function (wrap) {
      if (wrap !== except) {
        wrap.classList.remove("is-open");
        var trig = $(".context-trigger", wrap);
        if (trig) trig.setAttribute("aria-expanded", "false");
      }
    });
  }
  function selectOption(wrap, val) {
    var trigger = $(".context-trigger", wrap), label = $(".context-label", wrap), found = null;
    $$(".context-option", wrap).forEach(function (o) {
      var on = o.getAttribute("data-option-value") === val;
      o.setAttribute("aria-selected", String(on));
      if (on) found = o;
    });
    trigger.setAttribute("data-value", val);
    if (label) label.textContent = found ? found.textContent.trim() : (val || "—");
  }
  $$('.context-wrap[data-control="ContextMenu"]').forEach(function (wrap) {
    var trigger = $(".context-trigger", wrap);
    trigger.addEventListener("click", function (e) {
      e.stopPropagation();
      var open = !wrap.classList.contains("is-open");
      closeMenus(wrap);
      wrap.classList.toggle("is-open", open);
      trigger.setAttribute("aria-expanded", String(open));
    });
    $$(".context-option", wrap).forEach(function (opt) {
      opt.addEventListener("click", function (e) {
        e.stopPropagation();
        var val = opt.getAttribute("data-option-value") || "";
        selectOption(wrap, val);
        wrap.classList.remove("is-open");
        trigger.setAttribute("aria-expanded", "false");
        send("set", wrap.getAttribute("data-section"), wrap.getAttribute("data-key"), val);
      });
    });
  });
  document.addEventListener("click", function () { closeMenus(null); });

  $$('input[data-control="inputbar"]').forEach(function (input) {
    input.addEventListener("change", function () {
      var v = input.value.trim();
      if (v === "" && input.getAttribute("data-key") === "output_idx") v = "auto";
      send("set", input.getAttribute("data-section"), input.getAttribute("data-key"), v);
    });
  });

  function applySettings(s) {
    function ctl(sec, key) { return $('[data-section="' + sec + '"][data-key="' + key + '"]'); }
    function combo(sec, key, v) { var w = ctl(sec, key); if (w) selectOption(w, v); }
    function input(sec, key, v) { var i = ctl(sec, key); if (i) i.value = v; }
    function tog(sec, key, on) {
      var t = ctl(sec, key);
      if (t) { t.setAttribute("aria-checked", String(!!on)); t.setAttribute("data-value", String(!!on)); }
    }
    combo("h264_server", "encoder", s.encoder);
    input("monitor_server", "output_idx", s.output_idx === "auto" ? "" : s.output_idx);
    tog("monitor_server", "show_cursor", s.show_cursor);
    combo("virtual_display", "idd_auto_install", s.idd_auto);
    input("virtual_display", "idd_url", s.idd_url);
    input("rust", "scale_threads", s.scale_threads);
    tog("security", "enabled", s.security);
    pinValue = s.pin || "";
    tog("gui", "keep_in_tray", s.tray);
    tog("python", "debug", s.debug);
    setDebug(s.debug);
    syncSecurity();
  }

  // ---- Bindings ----
  var bound = {};
  function bind(name, text) {
    text = String(text);
    if (bound[name] === text) return; // do not touch the DOM when nothing changed (saves repaints on machines without a GPU)
    bound[name] = text;
    $$('[data-bind="' + name + '"]').forEach(function (el) { el.textContent = text; });
  }

  // ---- Plugin panels (FFmpeg / virtual display driver): hidden when already installed, shown while downloading ----
  var plugins = {};
  var pluginsEl = $("#plugins");
  var FADE_AFTER_MS = 10000;
  function ensurePlugin(p) {
    var rec = plugins[p.id];
    if (rec) return rec;
    var el = document.createElement("div");
    el.className = "panel plugin";
    el.innerHTML = '<div class="ffmpeg-row"><div class="ffmpeg-info"><div class="setting-name"></div>' +
      '<div class="setting-key mono"></div><div class="progress-track"><div class="progress-fill"></div></div></div>' +
      '<div class="ffmpeg-speed mono"></div></div>';
    $(".setting-name", el).textContent = p.name;
    pluginsEl.appendChild(el);
    rec = plugins[p.id] = { el: el, gone: null };
    return rec;
  }
  function removePlugin(id) {
    var rec = plugins[id];
    if (!rec) return;
    clearTimeout(rec.gone);
    if (rec.el.parentNode) rec.el.parentNode.removeChild(rec.el);
    delete plugins[id];
  }
  function updatePlugins(list) {
    list.forEach(function (p) {
      if (p.phase === "hidden") { removePlugin(p.id); return; }
      var rec = ensurePlugin(p), el = rec.el;
      var leaving = p.phase === "ready" && p.ready_ms >= FADE_AFTER_MS;
      if (leaving && el.classList.contains("is-leaving")) return;
      var txt = $(".setting-key", el), fill = $(".progress-fill", el), speed = $(".ffmpeg-speed", el);
      txt.textContent = p.text;
      txt.classList.toggle("is-error", p.phase === "error");
      speed.textContent = p.speed || "—";
      if (p.progress < 0) { fill.classList.add("indet"); fill.style.width = ""; }
      else { fill.classList.remove("indet"); fill.style.width = Math.round(p.progress * 100) + "%"; }
      if (leaving) {
        el.classList.add("is-leaving");
        rec.gone = setTimeout(function () { removePlugin(p.id); }, 1100);
      } else {
        el.classList.remove("is-leaving");
        clearTimeout(rec.gone);
      }
    });
  }

  // ---- Logs ----
  var logEl = $("#log-stream");
  var logTpl = $("#tpl-log-row");
  var emptyEl = $("#log-empty-state");
  var MAX_LINES = 4000;
  function addLogs(lines) {
    if (!lines.length) return;
    var nearBottom = logEl.scrollHeight - logEl.scrollTop - logEl.clientHeight < 48;
    if (emptyEl && emptyEl.parentNode) emptyEl.parentNode.removeChild(emptyEl);
    var frag = document.createDocumentFragment();
    lines.forEach(function (l) {
      var node = logTpl.content.firstElementChild.cloneNode(true);
      $(".log-tag", node).textContent = l.tag;
      $(".log-msg", node).textContent = l.msg;
      if (/^ERR/.test(l.msg)) node.classList.add("is-err");
      else if (/WARNING|CẢNH BÁO/.test(l.msg)) node.classList.add("is-warn");
      frag.appendChild(node);
    });
    logEl.appendChild(frag);
    while (logEl.children.length > MAX_LINES) logEl.removeChild(logEl.firstChild);
    if (nearBottom) logEl.scrollTop = logEl.scrollHeight;
  }
  function clearLogs() {
    logEl.innerHTML = "";
    if (emptyEl) logEl.appendChild(emptyEl);
  }
  var clearBtn = $('[data-action="logs.clear"]');
  if (clearBtn) clearBtn.addEventListener("click", function () { clearLogs(); send("clear"); });

  // ---- Connection request card on the Dashboard ----
  var card = $("#connect-card"), cardTimer = null;
  function hideConnect() {
    clearInterval(cardTimer);
    if (card) card.classList.remove("is-open");
  }
  function showConnect(p) {
    var nav = $('[data-nav="dashboard"]');
    if (nav && !nav.classList.contains("is-active")) nav.click(); // jump back to the Dashboard
    $("#connect-title").textContent = p.title;
    $("#connect-body").textContent = p.body;
    var box = $("#connect-actions");
    box.innerHTML = "";
    p.buttons.forEach(function (label, i) {
      var b = document.createElement("button");
      b.type = "button";
      b.className = "btn " + (i === 0 ? "btn-primary" : "btn-ghost");
      b.textContent = label;
      b.addEventListener("click", function () { hideConnect(); send("prompt", String(i)); });
      box.appendChild(b);
    });
    var end = Date.now() + p.ms, timer = $("#connect-timer");
    function tick() {
      var left = Math.max(0, Math.ceil((end - Date.now()) / 1000));
      timer.textContent = left + "s";
      if (left <= 0) hideConnect();
    }
    clearInterval(cardTimer);
    tick();
    cardTimer = setInterval(tick, 500);
    card.classList.add("is-open");
  }

  // ---- Connection PIN popup (the reveal eye is the one Windows draws inside password fields) ----
  var pinValue = "";
  var pinModal = $("#pin-modal"), pinInput = $("#pin-input"), pinErr = $("#pin-error");
  function openPin() {
    pinInput.value = pinValue;
    pinErr.textContent = "";
    pinModal.classList.add("is-open");
    setTimeout(function () { pinInput.focus(); }, 30);
  }
  function closePin() { pinModal.classList.remove("is-open"); }
  function savePin() {
    var v = pinInput.value.trim();
    if (v !== "" && !/^[0-9]{4,8}$/.test(v)) { pinErr.textContent = "PIN must be 4-8 digits."; return; }
    pinValue = v;
    closePin();
    send("set", "security", "pin", v);
  }
  $("#pin-set").addEventListener("click", openPin);
  $("#pin-cancel").addEventListener("click", closePin);
  $("#pin-save").addEventListener("click", savePin);
  // Block non-digits before they are inserted (no flicker). Only touch .value when something really has to change (e.g. a paste),
  // because assigning it makes the browser hide its own "show password" eye button.
  pinInput.addEventListener("beforeinput", function (e) {
    if (typeof e.data === "string" && /[^0-9]/.test(e.data)) e.preventDefault();
  });
  pinInput.addEventListener("input", function () {
    var clean = pinInput.value.replace(/[^0-9]/g, "").slice(0, 8);
    if (clean !== pinInput.value) pinInput.value = clean;
    if (pinErr.textContent) pinErr.textContent = "";
  });
  pinInput.addEventListener("keydown", function (e) { if (e.key === "Enter") savePin(); });
  pinModal.addEventListener("click", function (e) { if (e.target === pinModal) closePin(); });

  // ---- Devices list popup ----
  var devModal = $("#dev-modal"), devBox = $("#dev-list"), devCache = [];
  var CHEVRON = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><polyline points="6 9 12 15 18 9"></polyline></svg>';
  function closeDev() { devModal.classList.remove("is-open"); closeMenus(null); }
  function devMenu(d) {
    var wrap = document.createElement("div");
    wrap.className = "context-wrap dev-wrap";
    var t = document.createElement("button");
    t.type = "button";
    t.className = "context-trigger " + (d.allowed ? "dev-ok" : "dev-no");
    t.setAttribute("aria-haspopup", "listbox");
    t.innerHTML = '<span class="context-label"></span>' + CHEVRON;
    $(".context-label", t).textContent = d.allowed ? "Allowed" : "Rejected";
    var menu = document.createElement("div");
    menu.className = "context-menu";
    menu.setAttribute("role", "listbox");
    [["allowed", "Allowed"], ["rejected", "Rejected"], ["remove", "Remove"]].forEach(function (o) {
      var b = document.createElement("button");
      b.type = "button";
      b.className = "context-option" + (o[0] === "remove" ? " dev-remove" : "");
      b.setAttribute("role", "option");
      b.setAttribute("aria-selected", String((o[0] === "allowed") === d.allowed && o[0] !== "remove"));
      b.textContent = o[1];
      b.addEventListener("click", function (e) {
        e.stopPropagation();
        wrap.classList.remove("is-open");
        if ((o[0] === "allowed" && d.allowed) || (o[0] === "rejected" && !d.allowed)) return;
        send("device", d.id, o[0]);
      });
      menu.appendChild(b);
    });
    t.addEventListener("click", function (e) {
      e.stopPropagation();
      var open = !wrap.classList.contains("is-open");
      closeMenus(wrap);
      if (open) {
        var r = wrap.getBoundingClientRect(), lr = devBox.getBoundingClientRect();
        wrap.classList.toggle("up", r.bottom + 130 > lr.bottom && r.top - 130 > lr.top);
      }
      wrap.classList.toggle("is-open", open);
    });
    wrap.appendChild(t);
    wrap.appendChild(menu);
    return wrap;
  }
  function renderDevices(list) {
    devCache = list || [];
    devBox.innerHTML = "";
    if (!devCache.length) {
      var e = document.createElement("div");
      e.className = "dev-empty";
      e.textContent = "No devices yet. A device appears here after you choose \u201cAlways allow\u201d for it.";
      devBox.appendChild(e);
      return;
    }
    devCache.forEach(function (d) {
      var row = document.createElement("div");
      row.className = "dev-row";
      var meta = document.createElement("div");
      meta.className = "setting-meta";
      var n = document.createElement("span");
      n.className = "setting-name";
      n.textContent = d.name;
      var id = document.createElement("span");
      id.className = "setting-key dbg mono dev-id";
      id.textContent = d.id;
      meta.appendChild(n);
      meta.appendChild(id);
      row.appendChild(meta);
      row.appendChild(devMenu(d));
      devBox.appendChild(row);
    });
  }
  $("#dev-open").addEventListener("click", function () {
    renderDevices(devCache);
    devModal.classList.add("is-open");
    send("devices");
  });
  $("#dev-close").addEventListener("click", closeDev);
  devModal.addEventListener("click", function (e) { if (e.target === devModal) closeDev(); });
  document.addEventListener("keydown", function (e) {
    if (e.key !== "Escape") return;
    if (pinModal.classList.contains("is-open")) closePin();
    else if (devModal.classList.contains("is-open")) closeDev();
  });

  // Connection PIN and Devices list only make sense while Connection Security is on
  function syncSecurity() {
    var t = $('[data-section="security"][data-key="enabled"]');
    var on = !t || t.getAttribute("aria-checked") === "true";
    ["#row-pin", "#row-devices"].forEach(function (sel) {
      var row = $(sel);
      if (!row) return;
      row.classList.toggle("is-disabled", !on);
      row.setAttribute("aria-disabled", String(!on));
      $$("button", row).forEach(function (b) { b.disabled = !on; });
    });
    if (!on) { closePin(); closeDev(); }
  }

  // ---- Connected devices (Dashboard) ----
  var clientsBox = $("#clients-list"), clientsSig = "";
  var BOLT = '<svg class="cl-bolt" width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-label="Charging"><path d="M13 2 4 14h6l-1 8 9-12h-6z"></path></svg>';
  function renderClients(list) {
    var sig = JSON.stringify(list);
    if (sig === clientsSig) return;
    clientsSig = sig;
    clientsBox.innerHTML = "";
    if (!list.length) {
      var e = document.createElement("div");
      e.className = "dev-empty";
      e.textContent = "No device connected.";
      clientsBox.appendChild(e);
      return;
    }
    list.forEach(function (c) {
      var row = document.createElement("div");
      row.className = "cl-row";
      var disp = document.createElement("span");
      disp.className = "cl-disp mono";
      disp.textContent = c.display === null ? "n/a" : "#" + c.display;
      var meta = document.createElement("div");
      meta.className = "setting-meta";
      var n = document.createElement("span");
      n.className = "setting-name";
      n.textContent = c.name === null ? "n/a" : c.name;
      var id = document.createElement("span");
      id.className = "setting-key dbg mono";
      id.textContent = c.id === null ? "n/a" : c.id;
      meta.appendChild(n);
      meta.appendChild(id);
      var batt = document.createElement("span");
      batt.className = "cl-batt mono";
      batt.appendChild(document.createTextNode(c.battery === null ? "n/a" : c.battery + "%"));
      if (c.charging === true) batt.insertAdjacentHTML("beforeend", BOLT);
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "btn btn-ghost cl-btn";
      btn.textContent = "Disconnect";
      btn.addEventListener("click", function () { send("disconnect", String(c.key)); });
      row.appendChild(disp);
      row.appendChild(meta);
      row.appendChild(batt);
      row.appendChild(btn);
      clientsBox.appendChild(row);
    });
  }

  // ---- Prompt dialog (questions from the program) ----
  var modal = $("#modal");
  function showPrompt(p) {
    if (p.kind === "connect") { showConnect(p); return; }
    $("#modal-title").textContent = p.title;
    $("#modal-body").textContent = p.body;
    var box = $("#modal-actions");
    box.innerHTML = "";
    p.buttons.forEach(function (label, i) {
      var b = document.createElement("button");
      b.type = "button";
      b.className = "btn " + (i === 0 ? "btn-primary" : "btn-ghost");
      b.textContent = label;
      b.addEventListener("click", function () {
        modal.classList.remove("is-open");
        send("prompt", String(i));
      });
      box.appendChild(b);
    });
    modal.classList.add("is-open");
  }

  // ---- Links open in the default browser ----
  $$("a[href]").forEach(function (a) {
    a.addEventListener("click", function (e) {
      e.preventDefault();
      send("open", a.getAttribute("href"));
    });
  });
  document.addEventListener("contextmenu", function (e) {
    if (!document.body.classList.contains("debug")) e.preventDefault();
  });

  // ---- Entry point used by Rust: window.__de.push({...}) ----
  window.__de = {
    push: function (m) {
      if (m.init) {
        bind("host.os", m.init.os);
        bind("app.version", m.init.version);
        bind("app.description", m.init.description);
        setTheme(!!m.init.dark);
        applySettings(m.init.settings);
        clearLogs();
      }
      if (m.settings) applySettings(m.settings);
      if (m.status) {
        bind("server.state", m.status.state + (m.status.state === "Connected" && m.status.device ? " · " + m.status.device : ""));
        bind("ctl.resolution", m.status.resolution);
        bind("server.uptime", m.status.uptime);
      }
      if (m.encoder !== undefined) bind("h264.encoder_active", m.encoder);
      if (m.plugins) updatePlugins(m.plugins);
      if (m.logs) addLogs(m.logs);
      if (m.devices) renderDevices(m.devices);
      if (m.clients) renderClients(m.clients);
      if (m.note) toast(m.note.text, m.note.err, m.note.restart);
      if (m.prompt) showPrompt(m.prompt);
      if (m.prompt_cancel) { hideConnect(); modal.classList.remove("is-open"); }
    }
  };
  send("ready");
})();
