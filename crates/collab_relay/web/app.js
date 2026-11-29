(() => {
  "use strict";

  const $ = (id) => document.getElementById(id);
  const qs = (sel, root = document) => root.querySelector(sel);
  const qsa = (sel, root = document) => [...root.querySelectorAll(sel)];

  const store = {
    token: "",
    screen: "pair",
    state: null,
    selectedDiffIdx: 0,
    filesDir: "",
    selectedFile: null,
    alertFilter: "all",
    haptics: localStorage.getItem("nk_haptics") !== "0",
    voiceLang: localStorage.getItem("nk_vlang") || "id-ID",
    termHistIdx: -1,
    pollTimer: null,
    sse: null,
    lastApprovalKey: "",
    lastPingMs: null,
    selectedEngine: null,
    selectedEffort: "High",
    listening: false,
    recognition: null,
    waveTimer: null,
    lastRenderedMsgCount: -1,
    lastRenderedTermLen: -1
  };

  function vibrate(ms = 12) {
    if (store.haptics && navigator.vibrate) {
      try { navigator.vibrate(ms); } catch {}
    }
  }

  let toastT = null;
  function toast(msg) {
    const el = $("toast");
    el.textContent = msg;
    el.classList.add("show");
    clearTimeout(toastT);
    toastT = setTimeout(() => el.classList.remove("show"), 2200);
  }

  function esc(s) {
    return String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
  }

  function authHeaders() {
    return {
      "Content-Type": "application/json",
      "Authorization": "Bearer " + store.token
    };
  }

  async function api(path, opts = {}) {
    const t0 = performance.now();
    const res = await fetch(path, {
      method: opts.method || "GET",
      headers: opts.noAuth ? { "Content-Type": "application/json" } : authHeaders(),
      body: opts.body ? JSON.stringify(opts.body) : undefined
    });
    store.lastPingMs = Math.max(1, Math.round(performance.now() - t0));
    const ct = res.headers.get("content-type") || "";
    const data = ct.includes("json") ? await res.json() : await res.text();
    if (!res.ok) {
      const err = new Error(data?.error || ("HTTP " + res.status));
      err.status = res.status;
      throw err;
    }
    return data;
  }

  // Navigation
  const DOCK_SCREENS = new Set(["home", "chat", "term", "diff", "files", "alerts"]);
  function go(name) {
    vibrate(8);
    store.screen = name;
    qsa(".screen").forEach((s) => s.classList.toggle("active", s.id === "screen-" + name));
    const dock = $("dock");
    dock.classList.toggle("hidden", !DOCK_SCREENS.has(name));
    qsa(".dock-btn").forEach((b) => b.classList.toggle("active", b.dataset.nav === name));

    if (name === "pair") loadPairPublic();
    if (name === "files") loadFiles();
    if (name === "diff") renderDiff();
    if (name === "alerts") renderAlerts();
    if (name === "engine") renderEngineScreen();
    if (name === "voice") renderQueue();
    if (name === "chat") {
      const feed = $("chat-feed");
      requestAnimationFrame(() => { feed.scrollTop = feed.scrollHeight; });
    }
    if (name === "term") {
      const log = $("term-log");
      requestAnimationFrame(() => { log.scrollTop = log.scrollHeight; });
    }
  }

  qsa("[data-nav]").forEach((el) => {
    el.addEventListener("click", () => go(el.dataset.nav));
  });

  // Ring helper
  function setRing(elId, txtId, pct, suffix = "%") {
    const el = $(elId);
    const tx = $(txtId);
    if (!el || !tx) return;
    const circ = 2 * Math.PI * 9.5;
    const dash = ((circ * Math.min(100, Math.max(0, pct))) / 100).toFixed(2);
    const arc = qs(".ring-arc", el);
    if (arc) arc.setAttribute("stroke-dasharray", `${dash} ${circ.toFixed(2)}`);
    tx.textContent = `${pct}${suffix}`;
  }

  // Screen 01: Pair & Link
  async function loadPairPublic() {
    try {
      const [info, qrSvg] = await Promise.all([
        api("/api/pair-info", { noAuth: true }),
        fetch("/api/qr.svg").then((r) => r.text())
      ]);
      $("pair-qr").innerHTML = qrSvg;
      $("pair-version").textContent = "v" + info.version;
      $("pair-fp").textContent = `SHA256 ${info.fingerprint} · Zero Cloud Logs`;
      $("btn-connect").textContent = `Connect ${info.hostname}`;
      $("pair-host-meta").textContent = `${info.lan_ip}:${info.port} · ${info.workspace_name} (${info.branch})`;
      $("mode-lan").classList.toggle("active", !info.tunnel_active);
      $("mode-4g").classList.toggle("active", !!info.tunnel_active);
    } catch {
      $("pair-host-meta").textContent = "Server offline — start nakroth-mobile on PC";
    }
  }

  $("btn-connect").addEventListener("click", async () => {
    const tok = $("token-input").value.trim();
    if (!tok) { toast("Enter pairing token or scan QR"); return; }
    store.token = tok;
    localStorage.setItem("nk_token", tok);
    try {
      await pollState(true);
      toast("Connected");
      go("home");
    } catch {
      toast("Invalid token");
    }
  });

  $("mode-4g").addEventListener("click", async () => {
    if (!store.token) { toast("Connect first to enable 4G relay"); return; }
    toast("Starting cloudflared tunnel...");
    try {
      const r = await api("/api/tunnel", { method: "POST", body: { enable: true } });
      toast("4G Tunnel Live");
      await loadPairPublic();
      await pollState(true);
      if (r.public_url) $("pair-host-meta").textContent = r.public_url;
    } catch (e) {
      toast(e.message);
    }
  });

  $("mode-lan").addEventListener("click", async () => {
    if (!store.token) return;
    try {
      await api("/api/tunnel", { method: "POST", body: { enable: false } });
      toast("LAN Direct mode");
      await loadPairPublic();
    } catch {}
  });

  // Real-time SSE stream with automatic polling fallback
  function playApprovalChime() {
    vibrate([120, 60, 160]);
    try {
      const Ctx = window.AudioContext || window.webkitAudioContext;
      if (!Ctx) return;
      const ctx = new Ctx();
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(880, ctx.currentTime);
      osc.frequency.exponentialRampToValueAtTime(1174.66, ctx.currentTime + 0.12);
      gain.gain.setValueAtTime(0.08, ctx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.25);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start();
      osc.stop(ctx.currentTime + 0.26);
    } catch {}
  }

  function startSseStream() {
    if (!store.token || typeof EventSource === "undefined") return;
    if (store.sse) {
      try { store.sse.close(); } catch {}
      store.sse = null;
    }
    try {
      const es = new EventSource(`/api/events?token=${encodeURIComponent(store.token)}`);
      es.addEventListener("state", (ev) => {
        try {
          const data = JSON.parse(ev.data);
          // Preserve diffs from last full /api/state fetch when SSE streams lightweight diff-free state
          if ((!data.diffs || data.diffs.length === 0) && store.state?.diffs?.length) {
            data.diffs = store.state.diffs;
          }
          store.state = data;
          store.lastPingMs = store.lastPingMs ?? 8;
          renderAll(false);
        } catch {}
      });
      es.onerror = () => {
        // Fallback poll handles offline/reconnection seamlessly
      };
      store.sse = es;
    } catch {}
  }

  // Main State Poll (initial full state + periodic diff sync; SSE handles real-time streaming)
  async function pollState(force = false) {
    if (!store.token) return;
    const data = await api("/api/state");
    store.state = data;
    renderAll(force);
    if (!store.sse) startSseStream();
    schedulePoll();
  }

  function schedulePoll() {
    clearTimeout(store.pollTimer);
    if (!store.token) return;
    const busy = store.state?.agent?.busy || store.state?.terminal?.running;
    const hasSse = store.sse && store.sse.readyState === 1;
    store.pollTimer = setTimeout(() => {
      pollState(false).catch((e) => {
        if (e.status === 401) {
          clearTimeout(store.pollTimer);
          if (store.sse) { try { store.sse.close(); } catch {} store.sse = null; }
          toast("Session token rotated — re-pair");
          go("pair");
        } else {
          $("home-ping").textContent = "offline";
          schedulePoll();
        }
      });
    }, hasSse ? 6000 : (busy ? 1100 : 2500));
  }

  function renderAll(force) {
    const s = store.state;
    if (!s) return;
    const { host, agent, terminal, diffs } = s;
    const approvals = s.pending_approvals || [];
    const approvalKey = approvals.map((a) => a.id).join(",");
    if (approvalKey && approvalKey !== store.lastApprovalKey) {
      playApprovalChime();
      toast(`Approval needed: ${approvals[0].title}`);
    }
    store.lastApprovalKey = approvalKey;
    const totalPending = approvals.length + diffs.length;

    // Home
    $("home-ping").textContent = `${store.lastPingMs ?? 12}ms`;
    $("home-ctx").textContent = `${agent.context_pct}%`;
    $("home-cache").textContent = `${agent.cache_hit_pct}% cache`;
    $("home-diff-count").textContent = approvals.length
      ? `${approvals.length} Tool${approvals.length > 1 ? "s" : ""}`
      : (diffs.length === 1 ? "1 File" : `${diffs.length} Files`);
    $("home-diff-foot").textContent = approvals.length
      ? `${approvals[0].title} awaiting approval →`
      : (diffs.length
          ? `${diffs[0].path.split("/").pop()} +${diffs[0].additions} -${diffs[0].deletions} →`
          : "Working tree clean");
    $("dock-diff-dot").style.display = totalPending ? "block" : "none";

    const activeEng = agent.engines.find((e) => e.id === agent.active_engine);
    const engName = activeEng ? activeEng.name : agent.active_engine;
    $("home-engine-tag").textContent = `${agent.busy ? "RUNNING" : "LIVE"} · ${engName.toUpperCase()}`;
    $("home-ws-name").textContent = host.workspace_name;
    $("home-ws-branch").textContent = `${host.branch} · ${agent.active_model} (${agent.effort})`;

    setRing("home-ring", "home-ring-txt", agent.context_pct, "%");
    setRing("chat-ring", "chat-ring-txt", agent.context_pct, "");
    setRing("eng-ring", "eng-ring-txt", agent.context_pct, "%");

    // Unread alerts dot
    const unread = (agent.alerts || []).some((a) => !a.read);
    $("home-alert-dot").style.display = unread ? "block" : "none";

    // Home Engines list
    $("home-engines-list").innerHTML = agent.engines
      .filter((e) => e.available)
      .slice(0, 4)
      .map((e) => {
        const isAct = e.id === agent.active_engine;
        return `<button class="list-row" data-quick-eng="${esc(e.id)}">
          <span class="dot ${isAct ? "white" : "pass"}" style="margin-top:6px;"></span>
          <div class="list-row-body">
            <div class="list-row-top">
              <span class="list-row-title">${esc(e.name)}</span>
              <span class="list-row-time">${isAct ? "Active" : "Ready"}</span>
            </div>
            <div class="list-row-sub">${esc(e.default_model)} · ${esc(e.description)}</div>
          </div>
        </button>`;
      }).join("");
    qsa("[data-quick-eng]", $("home-engines-list")).forEach((btn) => {
      btn.addEventListener("click", async () => {
        await api("/api/engine", { method: "POST", body: { engine: btn.dataset.quickEng } });
        toast("Switched engine");
        await pollState(true);
        go("chat");
      });
    });

    // Home Terminal strip
    const exitTxt = terminal.running ? "running..." : `exit ${terminal.last_exit_code ?? 0}`;
    $("home-term-head").textContent = `${terminal.shell} · ${exitTxt}`;
    const lastLine = terminal.lines[terminal.lines.length - 1];
    $("home-term-sub").textContent = lastLine ? lastLine.text : "Pull up split terminal →";

    // Chat header & feed
    $("chat-title").textContent = host.workspace_name;
    $("chat-branch").textContent = host.branch;
    $("chat-model-pill").innerHTML = `<span class="dot ${agent.busy ? "warn" : "white"}"></span><span>${esc(agent.active_model)} · ${esc(agent.effort)}</span>`;

    const msgSig = `${agent.messages.length}:${agent.busy}:${diffs.length}`;
    if (force || store.lastRenderedMsgCount !== msgSig) {
      store.lastRenderedMsgCount = msgSig;
      renderChat(agent, diffs);
    }

    // Split terminal top chat peek
    $("split-chat-agent").textContent = `${engName.toUpperCase()} · ${agent.busy ? "THINKING..." : "LIVE IN BACKGROUND"}`;
    const lastMsg = agent.messages[agent.messages.length - 1];
    $("split-chat-preview").textContent = lastMsg ? lastMsg.text.replace(/\s+/g, " ").slice(0, 120) : "Tap to open chat...";

    // Terminal output
    $("term-shell-name").textContent = terminal.shell;
    $("term-pid-pill").textContent = terminal.running && terminal.pid ? `PID ${terminal.pid}` : "IDLE";
    const ex = terminal.last_exit_code;
    const exEl = $("term-exit-pill");
    exEl.textContent = terminal.running ? "RUNNING" : `EXIT ${ex ?? 0}`;
    exEl.className = "pill " + (terminal.running ? "warn" : (ex === 0 || ex == null ? "pass" : "warn"));

    const termSig = `${terminal.lines.length}:${terminal.running}`;
    if (force || store.lastRenderedTermLen !== termSig) {
      store.lastRenderedTermLen = termSig;
      const log = $("term-log");
      log.innerHTML = terminal.lines.map((l) => {
        const isOk = l.kind === "out" && /\b(ok|passed|finished|0 failed)\b/i.test(l.text);
        return `<div class="tline ${esc(l.kind)} ${isOk ? "ok" : ""}">${esc(l.text)}</div>`;
      }).join("");
      log.scrollTop = log.scrollHeight;
    }

    // Relay & Security screen
    $("relay-host").textContent = host.hostname;
    const modeTag = host.tunnel_mode || (host.tunnel_active ? "4G" : "LAN");
    $("relay-addr").textContent = host.tunnel_active && host.public_url
      ? `${modeTag} Relay · ${host.public_url}`
      : `LAN Direct · ${host.lan_ip}:${host.port} · ${store.lastPingMs ?? 12}ms`;
    $("relay-fp").textContent = `SHA256  ${host.fingerprint}`;
    if ($("relay-mode-pill")) {
      $("relay-mode-pill").textContent = modeTag;
    }
    $("relay-tunnel-sub").textContent = host.tunnel_active && host.public_url
      ? host.public_url
      : "Manage LAN, 4G Tunnel or VPS Relay in Nakroth Desktop → Settings → Phone connection";
    $("files-branch").textContent = host.branch;

    if (store.screen === "diff") renderDiff();
    if (store.screen === "voice") renderQueue();
    if (store.screen === "alerts") renderAlerts();
    if (store.screen === "engine") renderEngineScreen();
  }

  function renderMarkdown(text) {
    // Clean fenced code blocks + inline code without any unsafe HTML injection
    const parts = String(text || "").split(/```([a-zA-Z0-9_-]*)\n([\s\S]*?)```/g);
    let html = "";
    for (let i = 0; i < parts.length; i += 3) {
      const prose = parts[i];
      if (prose) {
        const safe = esc(prose).replace(/`([^`]+)`/g, '<code style="font-family:var(--font-mono);background:var(--lift);padding:1px 5px;border-radius:5px;font-size:12px;">$1</code>');
        html += `<div class="msg-ai-text">${safe}</div>`;
      }
      if (i + 2 < parts.length) {
        const lang = parts[i + 1] || "code";
        const code = parts[i + 2].replace(/\n$/, "");
        html += `<div class="msg-code">
          <div class="msg-code-head"><span>${esc(lang)}</span><button class="copy-code-btn" data-copy="${encodeURIComponent(code)}" style="color:var(--sec);font-size:10.5px;">Copy</button></div>
          <pre>${esc(code)}</pre>
        </div>`;
      }
    }
    return html;
  }

  function renderChat(agent, diffs) {
    const feed = $("chat-feed");
    let html = agent.messages.map((m) => {
      if (m.role === "user") {
        return `<div class="msg-block">
          <div class="msg-role">YOU · ${esc(m.ts)}</div>
          <div class="msg-user-text">${esc(m.text)}</div>
        </div>`;
      }
      const elap = m.elapsed_ms ? ` · ${(m.elapsed_ms / 1000).toFixed(1)}s` : "";
      return `<div class="msg-block">
        <div class="msg-role"><span class="dot white"></span>${esc(m.engine.toUpperCase())}${esc(elap)}</div>
        ${m.thought ? `<div class="msg-thought">${esc(m.thought)}</div>` : ""}
        ${renderMarkdown(m.text)}
      </div>`;
    }).join("");

    if (agent.busy) {
      html += `<div class="msg-block">
        <div class="msg-role"><span class="dot warn"></span>RUNNING ON HOST PC...</div>
        <div class="msg-thought">Executing prompt in workspace · Queue (${agent.queue.length})</div>
      </div>`;
    }

    if (diffs.length > 0) {
      const d = diffs[0];
      html += `<button class="alert-card hi" id="chat-diff-nudge" style="margin-top:8px;">
        <div class="alert-icon warn"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><polyline points="9 12 11 14 15 10"/></svg></div>
        <div style="flex:1;min-width:0;">
          <div style="font-size:13px;font-weight:600;color:var(--white);">${diffs.length} modified file waiting review</div>
          <div style="font-family:var(--font-mono);font-size:11px;color:var(--sec);margin-top:2px;">${esc(d.path)} (+${d.additions} -${d.deletions})</div>
        </div>
        <span style="font-size:12px;font-weight:600;color:var(--warn);align-self:center;">Review →</span>
      </button>`;
    }

    feed.innerHTML = html;
    qsa(".copy-code-btn", feed).forEach((btn) => {
      btn.addEventListener("click", () => {
        navigator.clipboard?.writeText(decodeURIComponent(btn.dataset.copy)).then(() => toast("Copied code"));
      });
    });
    const nudge = $("chat-diff-nudge");
    if (nudge) nudge.addEventListener("click", () => go("diff"));
    feed.scrollTop = feed.scrollHeight;
  }

  // Chat submit + Slash commands
  async function handleChatSend(rawText, forceQueue = false) {
    const txt = rawText.trim();
    if (!txt) return;
    if (txt === "/diff") { go("diff"); return; }
    if (txt === "/files") { go("files"); return; }
    if (txt === "/model") { go("engine"); return; }
    if (txt === "/queue") { go("voice"); return; }
    if (txt === "/stop") {
      await api("/api/stop", { method: "POST" });
      toast("Stop signal sent to Desktop agent");
      await pollState(true);
      return;
    }
    if (txt === "/clear") {
      await api("/api/chat/clear", { method: "POST" });
      toast("Thread cleared");
      await pollState(true);
      return;
    }
    if (txt === "/test") {
      go("term");
      await runTermCmd("cargo test");
      return;
    }
    vibrate(10);
    const res = await api("/api/chat", { method: "POST", body: { text: txt, queue: forceQueue } });
    toast(res.status === "queued" ? "Added to Prompt Queue" : "Sent to Agent");
    await pollState(true);
  }

  $("chat-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const inp = $("chat-input");
    const txt = inp.value;
    inp.value = "";
    try { await handleChatSend(txt, false); } catch (err) { toast(err.message); }
  });

  qsa(".cmd-chip").forEach((c) => {
    c.addEventListener("click", () => handleChatSend(c.dataset.cmd, false));
  });

  // Screen 04: Voice & Prompt Queue (100% Free Native Web Speech API)
  function updateLangUI() {
    $("voice-lang-btn").textContent = store.voiceLang === "id-ID" ? "ID (Indo)" : "EN (US)";
    $("btn-toggle-lang").textContent = store.voiceLang;
    $("relay-lang-sub").textContent = `Current: ${store.voiceLang === "id-ID" ? "id-ID (Bahasa Indonesia)" : "en-US (English)"}`;
  }
  updateLangUI();

  function toggleVoiceLang() {
    store.voiceLang = store.voiceLang === "id-ID" ? "en-US" : "id-ID";
    localStorage.setItem("nk_vlang", store.voiceLang);
    updateLangUI();
    toast("Voice: " + store.voiceLang);
  }
  $("voice-lang-btn").addEventListener("click", toggleVoiceLang);
  $("btn-toggle-lang").addEventListener("click", toggleVoiceLang);

  function setListening(on) {
    store.listening = on;
    $("voice-mic-btn").classList.toggle("live", on);
    $("voice-wave").classList.toggle("listening", on);
    $("voice-status").textContent = on ? `Listening (${store.voiceLang})...` : "Free Native OS Speech · Tap Mic";
    clearInterval(store.waveTimer);
    const bars = qsa(".wave-bar", $("voice-wave"));
    if (on) {
      store.waveTimer = setInterval(() => {
        bars.forEach((b) => { b.style.height = (10 + Math.floor(Math.random() * 52)) + "px"; });
      }, 130);
    } else {
      bars.forEach((b) => { b.style.height = "14px"; });
    }
  }

  $("voice-mic-btn").addEventListener("click", () => {
    vibrate(14);
    const SR = window.SpeechRecognition || window.webkitSpeechRecognition;
    if (!SR) {
      toast("Speech API needs Chrome/Safari HTTPS or localhost");
      return;
    }
    if (store.listening && store.recognition) {
      store.recognition.stop();
      setListening(false);
      return;
    }
    const rec = new SR();
    rec.lang = store.voiceLang;
    rec.interimResults = true;
    rec.continuous = true;
    store.recognition = rec;
    const base = $("voice-text").value ? $("voice-text").value.trim() + " " : "";
    rec.onresult = (ev) => {
      let txt = "";
      for (let i = 0; i < ev.results.length; i++) {
        txt += ev.results[i][0].transcript;
      }
      $("voice-text").value = base + txt;
    };
    rec.onerror = (e) => {
      toast("Mic: " + e.error);
      setListening(false);
    };
    rec.onend = () => setListening(false);
    try {
      rec.start();
      setListening(true);
    } catch (e) {
      toast("Mic error: " + e.message);
    }
  });

  $("voice-send-now").addEventListener("click", async () => {
    if (store.listening && store.recognition) store.recognition.stop();
    const txt = $("voice-text").value.trim();
    if (!txt) { toast("Dictate or type a prompt first"); return; }
    $("voice-text").value = "";
    await handleChatSend(txt, false);
    go("chat");
  });

  $("voice-add-queue").addEventListener("click", async () => {
    if (store.listening && store.recognition) store.recognition.stop();
    const txt = $("voice-text").value.trim();
    if (!txt) { toast("Dictate or type a prompt first"); return; }
    $("voice-text").value = "";
    await handleChatSend(txt, true);
    renderQueue();
  });

  function renderQueue() {
    const q = store.state?.agent?.queue || [];
    $("queue-count-label").textContent = `PROMPT QUEUE (${q.length})`;
    const wrap = $("queue-list");
    if (!q.length) {
      wrap.innerHTML = `<div class="empty-state">No queued prompts. Dictate or type above to queue follow-up turns.</div>`;
      return;
    }
    wrap.innerHTML = q.map((item, idx) => `<div class="queue-card">
      <div style="flex:1;min-width:0;">
        <div style="font-family:var(--font-mono);font-size:10.5px;color:var(--pass);margin-bottom:4px;">#${idx + 1} · ${idx === 0 ? "Next up" : "Queued"} · ${esc(item.ts)}</div>
        <div style="font-size:13px;color:var(--ink);">${esc(item.text)}</div>
      </div>
      <button data-rm-q="${esc(item.id)}" style="color:var(--mut);padding:4px 6px;">✕</button>
    </div>`).join("");
    qsa("[data-rm-q]", wrap).forEach((btn) => {
      btn.addEventListener("click", async () => {
        await api("/api/queue/remove", { method: "POST", body: { id: btn.dataset.rmQ } });
        await pollState(true);
      });
    });
  }

  // Screen 05: Engine & Effort
  function renderEngineScreen() {
    const agent = store.state?.agent;
    if (!agent) return;
    if (!store.selectedEngine) store.selectedEngine = agent.active_engine;
    store.selectedEffort = agent.effort;

    $("engine-grid").innerHTML = agent.engines.map((e) => {
      const act = e.id === store.selectedEngine;
      return `<button class="engine-card ${act ? "active" : ""}" data-eng="${esc(e.id)}">
        <div class="engine-name"><span class="dot ${act ? "mut" : (e.available ? "pass" : "mut")}" style="${act ? "background:#000" : ""}"></span>${esc(e.name)}</div>
        <div class="engine-sub">${esc(e.available ? e.default_model : "Not installed")}</div>
      </button>`;
    }).join("");
    qsa("[data-eng]", $("engine-grid")).forEach((b) => {
      b.addEventListener("click", () => {
        vibrate(8);
        store.selectedEngine = b.dataset.eng;
        renderEngineScreen();
      });
    });

    qsa(".effort-btn").forEach((b) => {
      b.classList.toggle("active", b.dataset.effort === store.selectedEffort);
      b.onclick = () => {
        vibrate(8);
        store.selectedEffort = b.dataset.effort;
        qsa(".effort-btn").forEach((x) => x.classList.toggle("active", x.dataset.effort === store.selectedEffort));
      };
    });

    const chosen = agent.engines.find((e) => e.id === store.selectedEngine);
    $("eng-active-label").textContent = chosen ? chosen.name : (agent.active_engine || "Nakroth Desktop");
    if ($("eng-model-label")) {
      $("eng-model-label").textContent = `${chosen ? chosen.default_model : "Desktop active model"} · Synced from Desktop`;
    }
  }

  $("btn-apply-engine").addEventListener("click", async () => {
    vibrate(14);
    try {
      await api("/api/engine", {
        method: "POST",
        body: {
          engine: store.selectedEngine,
          effort: store.selectedEffort
        }
      });
      toast("Synced with Nakroth Desktop");
      await pollState(true);
      go("chat");
    } catch (e) {
      toast(e.message);
    }
  });

  // Screen 06: Split Terminal
  async function runTermCmd(cmd) {
    if (!cmd.trim()) return;
    vibrate(10);
    try {
      await api("/api/terminal/run", { method: "POST", body: { command: cmd } });
      store.termHistIdx = -1;
      await pollState(true);
    } catch (e) {
      toast(e.message);
    }
  }

  $("term-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const inp = $("term-input");
    const cmd = inp.value;
    inp.value = "";
    await runTermCmd(cmd);
  });

  qsa(".skey").forEach((btn) => {
    btn.addEventListener("click", async () => {
      vibrate(8);
      const k = btn.dataset.key;
      const inp = $("term-input");
      const hist = store.state?.terminal?.history || [];
      if (k === "CTRLC") {
        const r = await api("/api/terminal/interrupt", { method: "POST" });
        toast(r.interrupted ? "^C Sent" : "No running process");
        await pollState(true);
      } else if (k === "CLEAR") {
        await api("/api/terminal/clear", { method: "POST" });
        await pollState(true);
      } else if (k === "ESC") {
        inp.value = "";
      } else if (k === "UP" && hist.length) {
        store.termHistIdx = store.termHistIdx < 0 ? hist.length - 1 : Math.max(0, store.termHistIdx - 1);
        inp.value = hist[store.termHistIdx];
        inp.focus();
      } else if (k === "DN" && hist.length) {
        if (store.termHistIdx >= 0 && store.termHistIdx < hist.length - 1) {
          store.termHistIdx++;
          inp.value = hist[store.termHistIdx];
        } else {
          store.termHistIdx = -1;
          inp.value = "";
        }
        inp.focus();
      } else if (k === "TAB") {
        inp.value += "  ";
        inp.focus();
      } else {
        inp.value += k;
        inp.focus();
      }
    });
  });

  // Screen 07: Nakroth Desktop Tool Approvals + Zero-Red Diff + Signature Slide-to-Apply
  function renderDiff() {
    const approvals = store.state?.pending_approvals || [];
    const diffs = store.state?.diffs || [];
    const totalPending = approvals.length + diffs.length;
    $("diff-count-pill").textContent = `${totalPending} pending`;
    const toolWrap = $("tool-approvals-wrap");
    if (toolWrap) {
      if (approvals.length) {
        toolWrap.innerHTML = `<div class="sec-label" style="margin-bottom:8px;">DESKTOP TOOL APPROVALS (${approvals.length})</div>` +
          approvals.map((p) => `
            <div class="telemetry-card" style="margin-bottom:10px;border-color:rgba(229,169,60,0.45);">
              <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:6px;">
                <span style="font-size:13.5px;font-weight:700;color:var(--white);">${esc(p.title)}</span>
                <span class="pill warn">Pending</span>
              </div>
              <div style="font-family:var(--font-mono);font-size:11.5px;color:var(--sec);white-space:pre-wrap;word-break:break-word;margin-bottom:12px;">${esc(p.detail)}</div>
              <div style="display:flex;gap:8px;">
                <button class="btn-primary" style="flex:1;height:40px;" data-tool-approve="${esc(p.id)}">Approve Tool</button>
                <button class="btn-secondary" style="width:92px;height:40px;" data-tool-reject="${esc(p.id)}">Decline</button>
              </div>
            </div>
          `).join("");
        qsa("[data-tool-approve]", toolWrap).forEach((btn) => {
          btn.addEventListener("click", async () => {
            vibrate(22);
            try {
              await api("/approve", { method: "POST", body: { task_id: btn.dataset.toolApprove } });
              toast("Tool approved on Desktop");
              await pollState(true);
            } catch (e) { toast(e.message); }
          });
        });
        qsa("[data-tool-reject]", toolWrap).forEach((btn) => {
          btn.addEventListener("click", async () => {
            vibrate(14);
            try {
              await api("/reject", { method: "POST", body: { task_id: btn.dataset.toolReject } });
              toast("Tool declined");
              await pollState(true);
            } catch (e) { toast(e.message); }
          });
        });
      } else {
        toolWrap.innerHTML = "";
      }
    }

    const pillsEl = $("diff-file-pills");
    const bodyEl = $("diff-body");

    if (!diffs.length) {
      $("diff-stat-pill").textContent = "+0 -0";
      pillsEl.innerHTML = "";
      bodyEl.innerHTML = approvals.length ? "" : `<div class="empty-state">
        <div style="color:var(--white);font-weight:600;margin-bottom:6px;">Working tree is clean</div>
        <div>No pending tool approvals or unstaged edits. Send a prompt to Nakroth Desktop from Chat.</div>
      </div>`;
      return;
    }

    if (store.selectedDiffIdx >= diffs.length) store.selectedDiffIdx = 0;
    const d = diffs[store.selectedDiffIdx];
    $("diff-stat-pill").textContent = `+${d.additions} -${d.deletions}`;

    pillsEl.innerHTML = diffs.map((item, idx) => {
      const short = item.path.split("/").pop();
      return `<button class="pill ${idx === store.selectedDiffIdx ? "white" : ""}" data-didx="${idx}">${esc(short)}</button>`;
    }).join("");
    qsa("[data-didx]", pillsEl).forEach((b) => {
      b.addEventListener("click", () => {
        store.selectedDiffIdx = Number(b.dataset.didx);
        renderDiff();
      });
    });

    const linesHtml = d.lines.map((l) => {
      const ln = l.new_ln ?? l.old_ln ?? "";
      const sg = l.kind === "add" ? "+" : l.kind === "del" ? "-" : l.kind === "hunk" ? "@@" : " ";
      return `<div class="dline ${esc(l.kind)}"><span class="dline-ln">${esc(ln)}</span><span class="dline-sg">${esc(sg)}</span><span>${esc(l.text)}</span></div>`;
    }).join("");

    bodyEl.innerHTML = `
      <div style="font-family:var(--font-mono);font-size:12px;font-weight:600;color:var(--white);margin-bottom:3px;">${esc(d.path)}</div>
      <div style="font-size:11.5px;color:var(--sec);margin-bottom:12px;">${esc(d.summary)} · ${d.staged ? "Staged" : "Unstaged"}</div>
      <div class="diff-box">${linesHtml}</div>
      ${d.staged ? `<div class="pill pass" style="margin-bottom:10px;">Already Staged ✓</div>` : `
      <div class="slide-track" id="slide-track">
        <div class="slide-fill" id="slide-fill"></div>
        <div class="slide-knob" id="slide-knob">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"><line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/></svg>
        </div>
        <span class="slide-label" id="slide-label">Slide to Apply &amp; Stage Hunk</span>
      </div>
      <button class="btn-link" id="btn-discard-diff">Decline &amp; Discard Working Changes</button>`}
    `;

    if (!d.staged) {
      wireSlideToApply(d.path);
      $("btn-discard-diff").addEventListener("click", async () => {
        if (!confirm(`Discard working tree edits in ${d.path}?`)) return;
        vibrate(16);
        try {
          await api("/api/diff/discard", { method: "POST", body: { path: d.path } });
          toast("Discarded " + d.path.split("/").pop());
          await pollState(true);
        } catch (e) { toast(e.message); }
      });
    }
  }

  function wireSlideToApply(filePath) {
    const track = $("slide-track");
    const knob = $("slide-knob");
    const fill = $("slide-fill");
    const label = $("slide-label");
    if (!track || !knob) return;

    let dragging = false, startX = 0, maxX = 0, curX = 0;

    const onDown = (e) => {
      dragging = true;
      startX = e.clientX;
      maxX = track.clientWidth - knob.clientWidth - 10;
      knob.setPointerCapture?.(e.pointerId);
      vibrate(8);
    };
    const onMove = (e) => {
      if (!dragging) return;
      curX = Math.max(0, Math.min(maxX, e.clientX - startX));
      knob.style.transform = `translateX(${curX}px)`;
      fill.style.width = `${curX + 30}px`;
    };
    const onUp = async () => {
      if (!dragging) return;
      dragging = false;
      if (curX >= maxX * 0.78) {
        knob.style.transform = `translateX(${maxX}px)`;
        fill.style.width = "100%";
        track.classList.add("done");
        label.textContent = "Applied & Staged ✓";
        vibrate(25);
        try {
          await api("/api/diff/approve", { method: "POST", body: { path: filePath } });
          toast("Staged " + filePath.split("/").pop());
          setTimeout(() => pollState(true), 450);
        } catch (e) {
          toast(e.message);
          knob.style.transform = "translateX(0)";
          fill.style.width = "0";
          track.classList.remove("done");
        }
      } else {
        knob.style.transform = "translateX(0)";
        fill.style.width = "0";
      }
      curX = 0;
    };

    knob.addEventListener("pointerdown", onDown);
    knob.addEventListener("pointermove", onMove);
    knob.addEventListener("pointerup", onUp);
    knob.addEventListener("pointercancel", onUp);
  }

  // Screen 08: Workspace Files
  async function loadFiles() {
    if (!store.token) return;
    const q = $("files-search").value.trim();
    try {
      const data = await api(`/api/files?dir=${encodeURIComponent(store.filesDir)}&q=${encodeURIComponent(q)}`);
      $("files-cwd").textContent = store.filesDir ? "/" + store.filesDir : "/";
      $("files-up-btn").style.visibility = store.filesDir && !q ? "visible" : "hidden";
      const list = $("files-list");
      if (!data.items.length) {
        list.innerHTML = `<div class="empty-state">No matching files.</div>`;
        return;
      }
      list.innerHTML = data.items.slice(0, 60).map((f) => {
        const icon = f.is_dir
          ? `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="#90909C" stroke-width="1.9"><path d="M3 7a2 2 0 0 1 2-2h4.2l2 2.2H19a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>`
          : `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="${f.path === store.selectedFile ? "#FFFFFF" : "#585864"}" stroke-width="1.9"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>`;
        const meta = f.git_status
          ? `<span style="color:var(--warn);font-family:var(--font-mono);font-size:10.5px;">${esc(f.git_status)}</span>`
          : (f.is_dir ? "" : `<span style="color:var(--mut);font-family:var(--font-mono);font-size:10px;">${(f.size / 1024).toFixed(1)}K</span>`);
        return `<button class="list-row" data-fpath="${esc(f.path)}" data-fdir="${f.is_dir ? "1" : "0"}">
          <span style="margin-top:2px;">${icon}</span>
          <div class="list-row-body">
            <div class="list-row-top">
              <span class="list-row-title" style="font-family:var(--font-mono);font-size:12.5px;">${esc(q ? f.path : f.name)}</span>
              ${meta}
            </div>
          </div>
        </button>`;
      }).join("");

      qsa("[data-fpath]", list).forEach((btn) => {
        btn.addEventListener("click", () => {
          if (btn.dataset.fdir === "1") {
            store.filesDir = btn.dataset.fpath;
            loadFiles();
          } else {
            openFilePreview(btn.dataset.fpath);
          }
        });
      });
    } catch (e) {
      toast(e.message);
    }
  }

  async function openFilePreview(relPath) {
    vibrate(8);
    store.selectedFile = relPath;
    try {
      const f = await api(`/api/file?path=${encodeURIComponent(relPath)}`);
      $("file-preview-wrap").style.display = "block";
      $("preview-path").textContent = f.path;
      $("preview-meta").textContent = `${f.lang} · ${f.total_lines} ln`;
      $("preview-lines").innerHTML = f.lines.map((line, i) =>
        `<div class="cline"><span class="cline-n">${String(i + 1).padStart(2, "0")}</span><span class="cline-s">${esc(line)}</span></div>`
      ).join("");
      $("file-preview-wrap").scrollIntoView({ behavior: "smooth", block: "nearest" });
    } catch (e) {
      toast(e.message);
    }
  }

  let searchTimer = null;
  $("files-search").addEventListener("input", () => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(loadFiles, 220);
  });

  $("files-up-btn").addEventListener("click", () => {
    const parts = store.filesDir.split("/").filter(Boolean);
    parts.pop();
    store.filesDir = parts.join("/");
    loadFiles();
  });

  $("btn-attach-file").addEventListener("click", () => {
    if (!store.selectedFile) return;
    vibrate(10);
    const inp = $("chat-input");
    inp.value = `Explain and review @${store.selectedFile} `;
    go("chat");
    inp.focus();
  });

  // Screen 09: Activity Alerts
  function renderAlerts() {
    const all = (store.state?.agent?.alerts || []).slice().reverse();
    const list = store.alertFilter === "all" ? all : all.filter((a) => a.kind === store.alertFilter);
    const wrap = $("alerts-list");
    if (!list.length) {
      wrap.innerHTML = `<div class="empty-state">No alerts in this category yet.</div>`;
      return;
    }
    wrap.innerHTML = list.map((a) => {
      const cls = a.kind === "approval" ? "warn" : a.kind === "build" ? "pass" : "";
      return `<button class="alert-card ${!a.read ? "hi" : ""}" data-alert-nav="${esc(a.screen)}">
        <div class="alert-icon ${cls}"><span class="dot ${cls || "white"}"></span></div>
        <div style="flex:1;min-width:0;">
          <div class="list-row-top">
            <span style="font-size:13.5px;font-weight:600;color:var(--white);">${esc(a.title)}</span>
            <span class="list-row-time">${esc(a.ts)}</span>
          </div>
          <div style="font-size:12px;color:var(--sec);margin-top:4px;line-height:1.4;">${esc(a.body)}</div>
        </div>
      </button>`;
    }).join("");
    qsa("[data-alert-nav]", wrap).forEach((b) => {
      b.addEventListener("click", () => go(b.dataset.alertNav || "home"));
    });
  }

  qsa("[data-af]", $("alert-filters")).forEach((btn) => {
    btn.addEventListener("click", () => {
      store.alertFilter = btn.dataset.af;
      qsa("[data-af]", $("alert-filters")).forEach((x) => x.classList.toggle("white", x === btn));
      renderAlerts();
    });
  });

  $("btn-mark-read").addEventListener("click", async () => {
    await api("/api/alerts/read", { method: "POST" });
    toast("All read");
    await pollState(true);
  });

  // Screen 10: Relay & Security
  $("sw-haptics").classList.toggle("on", store.haptics);
  $("sw-haptics").addEventListener("click", () => {
    store.haptics = !store.haptics;
    localStorage.setItem("nk_haptics", store.haptics ? "1" : "0");
    $("sw-haptics").classList.toggle("on", store.haptics);
    vibrate(14);
  });

  $("btn-show-qr").addEventListener("click", () => go("pair"));

  $("btn-rotate-token").addEventListener("click", () => {
    toast("Regenerate QR in Nakroth Desktop → Settings → Phone connection");
  });

  // Register installable PWA service worker
  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.register("/sw.js").catch(() => {});
  }

  // Boot: read ?token= from QR scan OR saved localStorage token
  (async function boot() {
    const params = new URLSearchParams(location.search);
    const urlTok = params.get("token") || params.get("pair");
    if (urlTok) {
      store.token = urlTok.trim();
      localStorage.setItem("nk_token", store.token);
      history.replaceState({}, "", "/");
    } else {
      store.token = localStorage.getItem("nk_token") || "";
    }
    $("token-input").value = store.token;

    if (store.token) {
      try {
        await pollState(true);
        go("home");
        return;
      } catch {
        // Fall through to Pair screen
      }
    }
    go("pair");
  })();
})();
