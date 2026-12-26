(() => {
  "use strict";

  const NODE_DEFS = {
    webhook_trigger: { cat: "Trigger", glyph: "WHK", icon: "webhook", label: "Webhook Trigger", desc: "Receive HTTP GET/POST/PUT", hasInput: false, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({}) },
    schedule_trigger: { cat: "Trigger", glyph: "SCH", icon: "schedule", label: "Schedule Trigger", desc: "Run on interval when active", reqFeature: "schedules", hasInput: false, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ interval_seconds: 60 }) },
    manual_trigger: { cat: "Trigger", glyph: "MAN", icon: "touch_app", label: "Manual Trigger", desc: "Start manually in editor", hasInput: false, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({}) },
    event_trigger: { cat: "Trigger", glyph: "EVT", icon: "sensors", label: "Event Trigger", desc: "Listen for workspace events", reqFeature: "schedules", hasInput: false, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ event_name: "api_down" }) },

    if_condition: { cat: "Flow", glyph: "IF", icon: "call_split", label: "IF Condition", desc: "Route True / False branches", hasInput: true, outputs: [{ id: "true", label: "TRUE" }, { id: "false", label: "FALSE" }], defaultConfig: () => ({ field: "user.plan", operator: "equals", value: "pro" }) },
    switch: { cat: "Flow", glyph: "SW", icon: "alt_route", label: "Switch", desc: "Route multiple cases", reqFeature: "advanced_nodes", hasInput: true, outputs: null, defaultConfig: () => ({ field: "event", cases: [{ value: "signup" }, { value: "upgrade" }] }) },
    loop_items: { cat: "Flow", glyph: "LOOP", icon: "repeat", label: "Loop Over Items", desc: "Split array & iterate batches", reqFeature: "advanced_nodes", hasInput: true, outputs: [{ id: "loop", label: "LOOP" }, { id: "done", label: "DONE" }], defaultConfig: () => ({ items_path: "items", batch_size: 1 }) },
    filter_sort: { cat: "Flow", glyph: "FLT", icon: "filter_list", label: "Filter & Sort", desc: "Filter and sort arrays cleanly", reqFeature: "advanced_nodes", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ items_path: "items", filter_field: "status", filter_operator: "equals", filter_value: "active", sort_field: "", sort_direction: "asc" }) },
    split_out: { cat: "Flow", glyph: "SPLT", icon: "splitscreen", label: "Split Out Items", desc: "Expand array field items", reqFeature: "advanced_nodes", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ field: "items" }) },
    merge: { cat: "Flow", glyph: "MRG", icon: "merge", label: "Merge", desc: "Combine incoming branches", reqFeature: "advanced_nodes", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({}) },
    delay: { cat: "Flow", glyph: "WAIT", icon: "hourglass_empty", label: "Wait / Delay", desc: "Pause execution (max 10s)", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ ms: 500 }) },
    wait_approval: { cat: "Flow", glyph: "APRV", icon: "verified_user", label: "Human Approval", desc: "Pause until approved by operator", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ title: "Approval Required", message: "Review payload before continuing." }) },
    sub_workflow: { cat: "Flow", glyph: "SUB", icon: "schema", label: "Sub-Workflow", desc: "Invoke another saved workflow", reqFeature: "advanced_nodes", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ workflow_id: "" }) },

    http_request: { cat: "Core", glyph: "HTTP", icon: "http", label: "HTTP Request", desc: "Call any REST API", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ method: "GET", url: "https://httpbin.org/anything?user={{user.name}}", headers: {}, body: null }) },
    set_json: { cat: "Core", glyph: "SET", icon: "edit_note", label: "Edit Fields (Set)", desc: "Set or merge JSON fields", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ mode: "merge", fields: { processed: true, trace_id: "{{$uuid}}" } }) },
    code_transform: { cat: "Core", glyph: "MAP", icon: "transform", label: "JSON Transform", desc: "Pick, omit, filter, or template", reqFeature: "advanced_nodes", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ operation: "pick", keys: ["user", "event"] }) },
    webhook_forward: { cat: "Core", glyph: "FWD", icon: "send", label: "Webhook Forward", desc: "POST payload to target URL", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ url: "https://httpbin.org/post", headers: {} }) },
    emit_event: { cat: "Core", glyph: "EMIT", icon: "bolt", label: "Emit Event", desc: "Trigger event-listening flows", reqFeature: "schedules", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ event_name: "order_created" }) },
    log: { cat: "Core", glyph: "LOG", icon: "terminal", label: "Console Log", desc: "Log payload to stdout & trace", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ message: "Audit log" }) },

    data_table: { cat: "Data", glyph: "TBL", icon: "table_chart", label: "Data Table", desc: "Insert, find, list, delete rows", reqFeature: "advanced_nodes", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ table_name: "events", operation: "insert", row: { user: "{{user.name}}", event: "{{event}}" }, limit: 20 }) },

    integration_action: { cat: "Integrations", glyph: "APP", icon: "extension", label: "App Integration", desc: "Run catalog SaaS integration action", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ integration_id: "slack", operation_id: "post_message", params: {}, body: { channel: "#general", text: "{{message}}" } }) },

    ai_agent: { cat: "AI", glyph: "AGT", icon: "smart_toy", label: "AI Agent", desc: "Tool-calling LLM + DB memory", reqFeature: "ai_nodes", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ provider: "openai", model: "gpt-4o-mini", system_prompt: "You are a helpful RustFlow assistant.", prompt: "{{message}}", session_key: "{{session_id}}", memory_window: 10, temperature: 0.2, tools: ["calculator", "current_time", "data_table_lookup", "data_table_insert"] }) },
    llm_chat: { cat: "AI", glyph: "LLM", icon: "neurology", label: "LLM Chat Model", desc: "OpenAI, Anthropic, Gemini, Ollama", reqFeature: "ai_nodes", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ provider: "openai", model: "gpt-4o-mini", system_prompt: "Be concise.", prompt: "{{message}}", temperature: 0.2 }) },
    vector_memory: { cat: "AI", glyph: "VEC", icon: "memory", label: "Vector Memory RAG", desc: "Upsert or search workspace embeddings", reqFeature: "ai_nodes", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ operation: "query", namespace: "default", query: "{{message}}", text: "", top_k: 4 }) },
    mcp_client: { cat: "AI", glyph: "MCP", icon: "hub", label: "MCP Client", desc: "Call external MCP server tool/JSON-RPC", reqFeature: "ai_nodes", hasInput: true, outputs: [{ id: "main", label: "" }], defaultConfig: () => ({ server_url: "https://example.com/mcp", tool_name: "search", arguments: {} }) },
  };

  const CRED_SCHEMAS = {
    http_bearer: [{ key: "token", label: "Bearer Token", secret: true }],
    http_basic: [{ key: "username", label: "Username" }, { key: "password", label: "Password", secret: true }],
    api_key: [{ key: "headerName", label: "Header Name", placeholder: "x-api-key" }, { key: "apiKey", label: "API Key", secret: true }],
    openai: [{ key: "apiKey", label: "OpenAI API Key", secret: true }, { key: "baseUrl", label: "Base URL (optional)", placeholder: "https://api.openai.com/v1" }],
    anthropic: [{ key: "apiKey", label: "Anthropic API Key", secret: true }, { key: "baseUrl", label: "Base URL (optional)" }],
    gemini: [{ key: "apiKey", label: "Gemini API Key", secret: true }],
    ollama: [{ key: "baseUrl", label: "Ollama Base URL", placeholder: "http://localhost:11434/v1" }],
    webhook_secret: [{ key: "headerName", label: "Header Name", placeholder: "x-webhook-secret" }, { key: "secret", label: "Secret", secret: true }],
  };

  const state = {
    user: null,
    effectiveRole: "viewer",
    workspaces: [],
    workspaceId: localStorage.getItem("rf_workspace_id") || null,
    plan: null,
    subscription: null,
    usage: null,
    publicPlans: [],
    billingCycle: "monthly",
    billingData: null,
    adminData: null,
    securityData: null,
    unlockedWdek: null,
    view: "dashboard",
    workflows: [],
    integrations: [],
    approvals: [],
    credentials: [],
    variables: [],
    tables: [],
    selectedTableId: null,
    templates: [],
    users: [],
    executions: [],
    selectedExecId: null,
    editor: {
      id: null, name: "Untitled Workflow", description: "", tags: [], active: false, version: 1,
      nodes: [], connections: [], stickyNotes: [], settings: {}, dirty: false,
      selectedNodeId: null, selectedWireId: null, modalNodeId: null, modalSubtab: "params", inspectorTab: "params",
      panX: 40, panY: 40, zoom: 1, wireDraft: null, pendingConnect: null,
      activeRun: null, liveNodeStates: new Map(), runHistory: [], undoStack: [], redoStack: [],
    },
    libCategory: "All",
    libSearch: "",
    authMode: "login",
    sse: null,
  };

  const $ = (id) => document.getElementById(id);

  function esc(str) {
    return String(str ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function genId(prefix) { return `${prefix}-${Math.random().toString(36).slice(2, 8)}`; }
  function fmtUsd(cents) { return cents === 0 ? "$0" : `$${(cents / 100).toFixed(cents % 100 === 0 ? 0 : 2)}`; }

  let toastTimer = null;
  function toast(msg, isError = false) {
    const el = $("toast");
    el.textContent = msg;
    el.className = isError ? "toast show error" : "toast show";
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { el.className = "toast"; }, 3400);
  }

  function applyTheme(theme) {
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("rf_theme", theme);
  }
  function toggleTheme() {
    const cur = document.documentElement.getAttribute("data-theme") || "dark";
    applyTheme(cur === "dark" ? "light" : "dark");
  }
  applyTheme(localStorage.getItem("rf_theme") || "dark");

  function fireConfetti() {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const layer = $("confettiLayer");
    const colors = ["#8b5cf6", "#06b6d4", "#3b82f6", "#22c55e", "#f59e0b"];
    for (let i = 0; i < 32; i++) {
      const p = document.createElement("div");
      p.className = "confetti-piece";
      p.style.left = `${Math.random() * 100}%`;
      p.style.background = colors[i % colors.length];
      p.style.animationDelay = `${Math.random() * 0.35}s`;
      layer.appendChild(p);
      setTimeout(() => p.remove(), 2200);
    }
  }

  async function api(url, opts = {}) {
    const headers = { "Content-Type": "application/json", ...(opts.headers || {}) };
    if (state.workspaceId) headers["X-Workspace-Id"] = state.workspaceId;
    const res = await fetch(url, { ...opts, headers, credentials: "same-origin" });
    const text = await res.text();
    let data = null;
    try { data = text ? JSON.parse(text) : null; } catch { data = { raw: text }; }

    if (res.status === 401 && !url.startsWith("/api/auth/") && !url.startsWith("/api/plans")) {
      showLandingMode();
      throw new Error("Please sign in to continue");
    }
    if (res.status === 402) {
      showUpgradePrompt(data);
      throw new Error(data?.error || "Plan upgrade required");
    }
    if (!res.ok) throw new Error(data?.error || `HTTP ${res.status}`);
    return data;
  }

  function showUpgradePrompt(errData) {
    openDialog("Upgrade Required", `
      <div style="margin-bottom:14px;">
        <span class="badge badge-pro" style="margin-bottom:8px;">${esc(errData?.code || "PLAN_LIMIT")}</span>
        <p style="margin:6px 0; font-size:14px; font-weight:600;">${esc(errData?.error || "Plan limit reached.")}</p>
        <p class="muted-sm">Upgrade your workspace subscription to unlock higher quotas, AI agents, schedules, and team collaboration.</p>
      </div>
      <div style="display:flex; gap:8px;">
        <button id="dlgGoBillingBtn" class="btn btn-primary" style="flex:1;" type="button">Compare Plans &amp; Upgrade</button>
        <button id="dlgDismissUpBtn" class="btn" type="button">Later</button>
      </div>
    `);
    $("dlgGoBillingBtn").addEventListener("click", () => { closeDialog(); switchView("billing"); });
    $("dlgDismissUpBtn").addEventListener("click", closeDialog);
  }

  // ---------------- LANDING & AUTH ----------------
  async function loadPublicPlans() {
    try { state.publicPlans = await api("/api/plans"); renderPublicPricing(); } catch { /* ignore */ }
  }

  function renderPlanFeaturesList(p) {
    const f = p.features || {};
    const okIco = `<span class="material-symbols-outlined text-ok" style="font-size:15px;">check_circle</span>`;
    const noIco = `<span class="material-symbols-outlined" style="font-size:15px;opacity:0.55;">cancel</span>`;
    return `
      <ul class="plan-features">
        <li style="display:flex;align-items:center;gap:7px;">${okIco}<span><strong>${p.max_active_workflows}</strong> Active Workflows</span></li>
        <li style="display:flex;align-items:center;gap:7px;">${okIco}<span><strong>${Number(p.max_monthly_executions).toLocaleString()}</strong> Monthly Executions</span></li>
        <li style="display:flex;align-items:center;gap:7px;">${okIco}<span><strong>${p.retention_days} days</strong> Execution Retention</span></li>
        <li style="display:flex;align-items:center;gap:7px;">${okIco}<span><strong>${p.max_team_members}</strong> Team Member(s)</span></li>
        <li style="display:flex;align-items:center;gap:7px;">${okIco}<span>Zero-Knowledge Keypair &amp; Vault</span></li>
        <li class="${f.schedules ? "" : "locked"}" style="display:flex;align-items:center;gap:7px;">${f.schedules ? okIco : noIco}<span>Schedules &amp; Event Triggers</span></li>
        <li class="${f.advanced_nodes ? "" : "locked"}" style="display:flex;align-items:center;gap:7px;">${f.advanced_nodes ? okIco : noIco}<span>Loops, Switch &amp; Data Tables</span></li>
        <li class="${f.ai_nodes ? "" : "locked"}" style="display:flex;align-items:center;gap:7px;">${f.ai_nodes ? okIco : noIco}<span>AI Agents, Tools &amp; Memory</span></li>
        <li class="${f.team_collab ? "" : "locked"}" style="display:flex;align-items:center;gap:7px;">${f.team_collab ? okIco : noIco}<span>Team Collaboration &amp; RBAC</span></li>
      </ul>
    `;
  }

  function renderPublicPricing() {
    const grid = $("publicPricingGrid");
    if (!grid) return;
    grid.innerHTML = state.publicPlans.map((p) => {
      const price = state.billingCycle === "annual" ? Math.round(p.price_annual_cents / 12) : p.price_monthly_cents;
      const popular = p.id === "pro";
      return `
        <div class="plan-card ${popular ? "popular" : ""}">
          <div>
            <div style="display:flex;justify-content:space-between;align-items:center;">
              <strong>${esc(p.name)}</strong>
              ${popular ? `<span class="badge badge-pro">Popular</span>` : ""}
            </div>
            <div class="plan-price">${fmtUsd(price)} <span>/ mo${state.billingCycle === "annual" && price > 0 ? " (billed yearly)" : ""}</span></div>
            <div class="muted-sm">${esc(p.tagline)}</div>
            ${renderPlanFeaturesList(p)}
          </div>
          <button class="btn ${popular ? "btn-primary" : ""} btn-block" data-pub-plan="${esc(p.id)}" type="button">
            ${p.price_monthly_cents === 0 ? "Start Free" : `Get ${esc(p.name)}`}
          </button>
        </div>
      `;
    }).join("");
    grid.querySelectorAll("[data-pub-plan]").forEach((b) => b.addEventListener("click", () => openAuthModal("register")));
  }

  function showLandingMode() {
    state.unlockedWdek = null;
    $("appRoot").classList.add("hidden");
    $("publicLanding").classList.remove("hidden");
    loadPublicPlans();
  }

  function openAuthModal(mode = "login") {
    state.authMode = mode;
    $("authRegisterNameGroup").classList.toggle("hidden", mode === "login");
    $("authTitle").textContent = mode === "login" ? "Sign in to RustFlow" : "Create Free Account";
    $("authSubmitBtn").textContent = mode === "login" ? "Sign In" : "Create Free Workspace";
    $("authToggleModeBtn").textContent = mode === "login" ? "Create Free Account" : "Already have an account? Sign In";
    if (mode === "register") { $("authEmailInput").value = ""; $("authPassInput").value = ""; }
    $("authOverlay").classList.add("open");
  }
  function closeAuthModal() { $("authOverlay").classList.remove("open"); }

  async function bootstrapSession() {
    await loadPublicPlans();
    try {
      const me = await api("/api/auth/me");
      state.user = me.user;
      state.workspaceId = me.workspace_id;
      state.effectiveRole = me.effective_role;
      state.workspaces = me.workspaces || [];
      state.plan = me.plan;
      state.subscription = me.subscription;
      state.usage = me.usage;
      state.unlockedWdek = null;
      localStorage.setItem("rf_workspace_id", state.workspaceId);

      closeAuthModal();
      $("publicLanding").classList.add("hidden");
      $("appRoot").classList.remove("hidden");
      renderSidebar();
      connectSSE();
      await tryUnlockWorkspaceKeySilently();
      await loadAllWorkspaceData();
    } catch {
      showLandingMode();
    }
  }

  async function tryUnlockWorkspaceKeySilently() {
    try {
      if (!window.RustFlowZK || !state.user) return;
      const sec = await api("/api/security/overview");
      state.securityData = sec;
      const myEnv = (sec.envelopes || []).find((e) => e.user_id === state.user.id);
      if (myEnv?.wrapped_key) {
        state.unlockedWdek = await window.RustFlowZK.unwrapWorkspaceKey(state.user.id, myEnv.wrapped_key);
      }
    } catch { /* device key may be on another device until restored */ }
  }

  function renderSidebar() {
    if (!state.user) return;
    const initials = (state.user.name || state.user.email || "U").split(/\s+/).map((s) => s[0]).join("").slice(0, 2).toUpperCase();
    $("userAvatar").textContent = initials || "U";
    $("userNameLabel").textContent = state.user.name || state.user.email;
    $("userRoleLabel").textContent = state.user.is_platform_admin ? `${state.effectiveRole} · admin` : state.effectiveRole;
    if ($("topbarAvatar")) $("topbarAvatar").textContent = initials || "U";
    if ($("topbarUserName")) $("topbarUserName").textContent = state.user.name || state.user.email;
    $("navAdminBtn").classList.toggle("hidden", !state.user.is_platform_admin);

    $("workspaceSelect").innerHTML = state.workspaces.map((w) => `<option value="${esc(w.id)}" ${w.id === state.workspaceId ? "selected" : ""}>${esc(w.name)}</option>`).join("");

    const p = state.plan || { name: "Free", max_monthly_executions: 500 };
    const u = state.usage || { executions_count: 0 };
    $("sidebarPlanBadge").textContent = p.name.toUpperCase();
    if ($("sidebarQuotaTier")) $("sidebarQuotaTier").textContent = `${p.name.toUpperCase()} PLAN`;
    $("sidebarUsageLabel").textContent = `${Number(u.executions_count).toLocaleString()} / ${Number(p.max_monthly_executions).toLocaleString()} runs`;
    const pct = Math.min(100, Math.round((u.executions_count / Math.max(1, p.max_monthly_executions)) * 100));
    if ($("sidebarQuotaPct")) $("sidebarQuotaPct").textContent = `${pct}%`;
    $("sidebarUsageBar").style.width = `${pct}%`;
  }

  async function loadAllWorkspaceData() {
    const [wfs, creds, approvals] = await Promise.all([api("/api/workflows"), api("/api/credentials"), api("/api/approvals").catch(() => [])]);
    state.workflows = wfs;
    state.credentials = creds;
    state.approvals = approvals;
    updateApprovalsBadge();
    await switchView(state.view);
  }

  function updateApprovalsBadge() {
    const pending = (state.approvals || []).filter((a) => a.status === "pending").length;
    const badge = $("navApprovalsBadge");
    if (!badge) return;
    badge.textContent = String(pending);
    badge.classList.toggle("hidden", pending === 0);
  }

  function connectSSE() {
    if (state.sse) state.sse.close();
    const es = new EventSource("/api/events");
    es.onopen = () => { $("sseDot").classList.add("connected"); $("sseLabel").textContent = "Live"; };
    es.onerror = () => { $("sseDot").classList.remove("connected"); $("sseLabel").textContent = "Offline"; };
    es.addEventListener("rustflow", (ev) => { try { handleLiveEvent(JSON.parse(ev.data)); } catch { /* ignore */ } });
    state.sse = es;
  }

  function handleLiveEvent(msg) {
    if (state.view === "editor" && msg.workflow_id === state.editor.id) {
      if (msg.type === "execution_started") { state.editor.liveNodeStates.clear(); renderEditorNodes(); }
      else if (msg.type === "node_started" && msg.node_id) { state.editor.liveNodeStates.set(msg.node_id, { status: "running", duration_ms: 0 }); renderEditorNodes(); }
      else if (msg.type === "node_finished" && msg.node_id && msg.step) { state.editor.liveNodeStates.set(msg.node_id, msg.step); renderEditorNodes(); }
      else if (msg.type === "execution_finished") { loadEditorRunHistory(); }
    }
    if (msg.type === "execution_finished") {
      api("/api/auth/me").then((me) => { state.plan = me.plan; state.usage = me.usage; renderSidebar(); }).catch(() => {});
      if (state.view === "dashboard") loadDashboard();
      if (state.view === "executions") loadGlobalExecutions();
    }
  }

  // ---------------- NAVIGATION & COMMAND PALETTE ----------------
  async function switchView(viewName) {
    state.view = viewName;
    $("appRoot").classList.toggle("editor-fullscreen", viewName === "editor");
    document.querySelectorAll(".nav-item").forEach((b) => b.classList.toggle("active", b.dataset.view === viewName));
    document.querySelectorAll(".page-view, .editor-view").forEach((s) => s.classList.remove("active"));
    const target = $(`view-${viewName}`);
    if (target) target.classList.add("active");

    if (viewName === "dashboard") await loadDashboard();
    else if (viewName === "workflows") await loadWorkflowsView();
    else if (viewName === "integrations") await loadIntegrationsView();
    else if (viewName === "executions") await loadGlobalExecutions();
    else if (viewName === "approvals") await loadApprovalsView();
    else if (viewName === "credentials") await loadCredentialsView();
    else if (viewName === "variables") await loadVariablesView();
    else if (viewName === "tables") await loadTablesView();
    else if (viewName === "templates") await loadTemplatesView();
    else if (viewName === "security") await loadSecurityView();
    else if (viewName === "billing") await loadBillingView();
    else if (viewName === "settings") await loadSettingsView();
    else if (viewName === "admin") await loadAdminView();
    else if (viewName === "editor") { renderEditorAll(); setTimeout(fitView, 20); }
  }

  function openCommandPalette() {
    $("cmdPaletteBackdrop").classList.add("open");
    $("cmdPaletteInput").value = "";
    renderCommandPalette("");
    $("cmdPaletteInput").focus();
  }
  function closeCommandPalette() { $("cmdPaletteBackdrop").classList.remove("open"); }

  function renderCommandPalette(q) {
    const query = q.trim().toLowerCase();
    const cmds = [
      { label: "New Workflow", icon: "add_circle", hint: "Action", run: startNewWorkflowInEditor },
      { label: "Toggle Dark / Light Theme", icon: "contrast", hint: "Theme", run: toggleTheme },
      { label: "Go to Overview Dashboard", icon: "dashboard", hint: "View", run: () => switchView("dashboard") },
      { label: "Go to Workflows", icon: "account_tree", hint: "View", run: () => switchView("workflows") },
      { label: "Go to App Integrations Marketplace", icon: "extension", hint: "Catalog", run: () => switchView("integrations") },
      { label: "Go to Human Approvals", icon: "verified_user", hint: "Queue", run: () => switchView("approvals") },
      { label: "Go to Security & Zero-Knowledge Vault", icon: "shield_lock", hint: "Security", run: () => switchView("security") },
      { label: "Go to Plan & Billing", icon: "payments", hint: "Billing", run: () => switchView("billing") },
      { label: "Go to Templates", icon: "apps", hint: "View", run: () => switchView("templates") },
      ...(state.user?.is_platform_admin ? [{ label: "Go to Platform Admin Console", icon: "admin_panel_settings", hint: "Admin", run: () => switchView("admin") }] : []),
      ...state.workflows.map((w) => ({ label: `Open Workflow: ${w.name}`, icon: "play_arrow", hint: w.active ? "Active" : "Draft", run: () => openWorkflowInEditor(w.id) })),
    ];
    const filtered = cmds.filter((c) => !query || c.label.toLowerCase().includes(query) || c.hint.toLowerCase().includes(query));
    $("cmdPaletteList").innerHTML = filtered.map((c, idx) => `
      <button class="cmd-item" type="button" data-cmd-idx="${idx}">
        <span style="display:inline-flex;align-items:center;gap:9px;"><span class="material-symbols-outlined" style="font-size:17px;color:var(--cyan);">${esc(c.icon || "bolt")}</span><span>${esc(c.label)}</span></span>
        <span class="badge badge-muted">${esc(c.hint)}</span>
      </button>
    `).join("") || `<div class="empty-state">No matching commands.</div>`;

    $("cmdPaletteList").querySelectorAll("[data-cmd-idx]").forEach((b) => {
      b.addEventListener("click", () => {
        closeCommandPalette();
        filtered[Number(b.dataset.cmdIdx)].run();
      });
    });
  }

  // ---------------- INTERACTIVE DASHBOARD + GAMIFICATION ----------------
  async function loadDashboard() {
    const [stats, wfs, gam] = await Promise.all([api("/api/dashboard"), api("/api/workflows"), api("/api/gamification")]);
    state.workflows = wfs;
    if (stats.plan) state.plan = stats.plan;
    if (stats.usage) state.usage = stats.usage;
    renderSidebar();

    const hr = new Date().getHours();
    const salutation = hr < 12 ? "Good morning" : hr < 18 ? "Good afternoon" : "Good evening";
    $("dashGreeting").textContent = `${salutation}, ${state.user?.name || "Builder"}`;

    const ws = state.workspaces.find((w) => w.id === state.workspaceId);
    const p = stats.plan || { name: "Free", max_active_workflows: 3, max_monthly_executions: 500 };
    const u = stats.usage || { executions_count: 0 };
    $("dashboardWsSubtitle").textContent = `Workspace: ${ws?.name || "Default"} · Plan: ${p.name} · Weekly runs: ${gam.weekly_executions}`;

    // Onboarding checklist
    const dismissed = localStorage.getItem("rf_onboard_dismissed") === "1";
    const hasKey = Boolean(state.user?.public_key);
    const ob = $("onboardingBanner");
    if (!dismissed && (wfs.length === 0 || !hasKey || stats.total_executions === 0)) {
      ob.classList.remove("hidden");
      ob.innerHTML = `
        <div>
          <strong>Getting Started with RustFlow</strong>
          <div class="muted-sm" style="margin-top:4px; display:flex; gap:14px; flex-wrap:wrap; align-items:center;">
            <span style="display:inline-flex;align-items:center;gap:4px;"><span class="material-symbols-outlined" style="font-size:15px;color:${wfs.length > 0 ? "var(--ok)" : "var(--outline)"};">${wfs.length > 0 ? "check_circle" : "radio_button_unchecked"}</span> Create 1st workflow</span>
            <span style="display:inline-flex;align-items:center;gap:4px;"><span class="material-symbols-outlined" style="font-size:15px;color:${stats.total_executions > 0 ? "var(--ok)" : "var(--outline)"};">${stats.total_executions > 0 ? "check_circle" : "radio_button_unchecked"}</span> Run 1st execution</span>
            <span style="display:inline-flex;align-items:center;gap:4px;"><span class="material-symbols-outlined" style="font-size:15px;color:${hasKey ? "var(--ok)" : "var(--outline)"};">${hasKey ? "check_circle" : "radio_button_unchecked"}</span> Generate Zero-Knowledge keypair</span>
          </div>
        </div>
        <div style="display:flex; gap:8px;">
          ${!hasKey ? `<button id="obSetupZkBtn" class="btn btn-sm btn-primary" type="button">Setup Zero-Knowledge Keys</button>` : ""}
          <button id="obDismissBtn" class="btn btn-sm" type="button">Dismiss</button>
        </div>
      `;
      if ($("obSetupZkBtn")) $("obSetupZkBtn").addEventListener("click", () => switchView("security"));
      $("obDismissBtn").addEventListener("click", () => { localStorage.setItem("rf_onboard_dismissed", "1"); ob.classList.add("hidden"); });
    } else {
      ob.classList.add("hidden");
    }

    const total = stats.total_executions || 0;
    const okCount = stats.success_executions || 0;
    const errCount = stats.error_executions || 0;
    const rate = total ? Math.round((okCount / total) * 100) : 100;

    $("dashboardKpis").innerHTML = `
      <article class="kpi-card">
        <div class="kpi-top"><span class="kpi-label">Active Workflows</span><span class="material-symbols-outlined text-violet">account_tree</span></div>
        <div class="kpi-val">${stats.active_workflows} / ${p.max_active_workflows}</div>
        <div class="kpi-sub">${wfs.length} total saved flows</div>
      </article>
      <article class="kpi-card">
        <div class="kpi-top"><span class="kpi-label">Monthly Runs</span><span class="material-symbols-outlined text-cyan">play_circle</span></div>
        <div class="kpi-val">${Number(u.executions_count).toLocaleString()}</div>
        <div class="kpi-sub">Quota ${Number(p.max_monthly_executions).toLocaleString()} runs</div>
      </article>
      <article class="kpi-card">
        <div class="kpi-top"><span class="kpi-label">Successful Runs</span><span class="material-symbols-outlined text-ok">check_circle</span></div>
        <div class="kpi-val">${Number(okCount).toLocaleString()}</div>
        <div class="kpi-sub text-ok">${rate}% reliability</div>
      </article>
      <article class="kpi-card">
        <div class="kpi-top"><span class="kpi-label">Failed / Latency</span><span class="material-symbols-outlined ${errCount > 0 ? "text-amber" : "text-ok"}">speed</span></div>
        <div class="kpi-val">${errCount} <span style="font-size:15px;color:var(--ink-muted)">/ ${stats.avg_duration_ms}ms</span></div>
        <div class="kpi-sub">${hasKey ? "Zero-Knowledge Key Active" : "Setup ZK Device Key"}</div>
      </article>
    `;

    if ($("dashCredSummaryBox")) {
      $("dashCredSummaryBox").innerHTML = state.credentials.length
        ? `<div style="display:flex;flex-direction:column;gap:8px;">${state.credentials.slice(0, 4).map((c) => `
            <div style="display:flex;align-items:center;justify-content:space-between;padding:8px 10px;border-radius:8px;background:var(--surface-low);border:1px solid var(--border);">
              <div><strong style="font-size:12.5px;">${esc(c.name)}</strong><div class="muted-sm" style="font-size:11px;">${esc(c.cred_type)}</div></div>
              <span class="badge ${c.is_zk ? "badge-ok" : "badge-pro"}">${c.is_zk ? "ZK E2E" : "AES-GCM"}</span>
            </div>
          `).join("")}</div>`
        : `<div class="empty-state">No credentials connected yet.</div>`;
    }

    // Reliability SVG Ring
    $("dashSuccessPct").textContent = `${rate}%`;
    const circ = 2 * Math.PI * 36;
    const dashOk = (rate / 100) * circ;
    $("dashReliabilityViz").innerHTML = `
      <div style="display:flex; align-items:center; gap:20px; flex-wrap:wrap;">
        <svg width="96" height="96" viewBox="0 0 96 96">
          <circle cx="48" cy="48" r="36" fill="none" stroke="var(--border-strong)" stroke-width="9"></circle>
          <circle cx="48" cy="48" r="36" fill="none" stroke="url(#rfRingGrad)" stroke-width="9"
            stroke-dasharray="${dashOk} ${circ}" stroke-linecap="round" transform="rotate(-90 48 48)"></circle>
          <defs><linearGradient id="rfRingGrad" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#8b5cf6"/><stop offset="100%" stop-color="#06b6d4"/></linearGradient></defs>
          <text x="48" y="52" text-anchor="middle" fill="var(--ink)" font-weight="800" font-size="14">${rate}%</text>
        </svg>
        <div style="flex:1; min-width:160px;">
          <div style="display:flex; justify-content:space-between; margin-bottom:6px;"><span>Succeeded</span><strong style="color:var(--ok)">${okCount}</strong></div>
          <div style="display:flex; justify-content:space-between; margin-bottom:6px;"><span>Failed</span><strong style="color:var(--err)">${errCount}</strong></div>
          <div style="display:flex; justify-content:space-between;"><span>Weekly Activity</span><strong>${gam.weekly_executions} runs</strong></div>
        </div>
      </div>
    `;

    // Gamification Milestones
    $("gamifyLevelBadge").textContent = `LVL ${gam.level} · ${gam.xp} XP`;
    $("dashGamificationBox").innerHTML = `
      <div class="muted-sm">${gam.unlocked_count} of ${gam.total_milestones} milestones unlocked</div>
      <div class="milestone-grid">
        ${(gam.milestones || []).map((m) => `
          <div class="milestone-pill ${m.unlocked ? "unlocked" : ""}" title="${esc(m.desc)}">
            <div style="font-weight:700; font-size:12px; display:flex; align-items:center; gap:5px;"><span class="material-symbols-outlined" style="font-size:15px;color:${m.unlocked ? "var(--cyan)" : "var(--ink-muted)"};">${m.unlocked ? "star" : "star_border"}</span><span>${esc(m.title)}</span></div>
            <div class="muted-sm" style="font-size:11px;">${esc(m.desc)}</div>
          </div>
        `).join("")}
      </div>
    `;

    // Recent Projects Preview Cards
    $("dashWorkflowsList").innerHTML = wfs.length
      ? `<div class="project-cards-grid">
          ${wfs.slice(0, 6).map((w) => `
            <div class="project-mini-card" data-open-wf="${esc(w.id)}">
              <div style="display:flex; justify-content:space-between; align-items:center; gap:6px;">
                <strong style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(w.name)}</strong>
                <span class="badge ${w.active ? "badge-ok" : "badge-muted"}">${w.active ? "Live" : "Draft"}</span>
              </div>
              <div class="muted-sm" style="margin-top:6px;">${Array.isArray(w.nodes) ? w.nodes.length : 0} nodes &middot; ${esc(w.updated_at.slice(0, 10))}</div>
            </div>
          `).join("")}
        </div>`
      : `<div class="empty-state">No workflows yet. Click "+ New Workflow" or try AI Build.</div>`;

    $("dashWorkflowsList").querySelectorAll("[data-open-wf]").forEach((el) => el.addEventListener("click", () => openWorkflowInEditor(el.dataset.openWf)));

    const wfNames = new Map(wfs.map((w) => [w.id, w.name]));
    const rec = stats.recent_executions || [];
    $("dashExecutionsList").innerHTML = rec.length
      ? `<table class="data-table"><thead><tr><th>Workflow</th><th>Trigger</th><th>Status</th><th>Time</th></tr></thead><tbody>
          ${rec.map((ex) => `
            <tr style="cursor:pointer" data-open-exec="${esc(ex.id)}">
              <td>${esc(wfNames.get(ex.workflow_id) || ex.workflow_id.slice(0, 8))}</td>
              <td><span class="badge badge-muted">${esc(ex.trigger_mode)}</span></td>
              <td><span class="badge badge-${esc(ex.status)}">${esc(ex.status)}</span></td>
              <td>${ex.duration_ms}ms</td>
            </tr>
          `).join("")}
        </tbody></table>`
      : `<div class="empty-state">No executions yet.</div>`;

    $("dashExecutionsList").querySelectorAll("[data-open-exec]").forEach((tr) => tr.addEventListener("click", async () => { state.selectedExecId = tr.dataset.openExec; await switchView("executions"); }));
  }

  // ---------------- SECURITY & ZERO-KNOWLEDGE DASHBOARD ----------------
  async function loadSecurityView() {
    const data = await api("/api/security/overview");
    state.securityData = data;
    const st = data.encryption_status;

    $("secStatusKpis").innerHTML = `
      <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Device Keypair</span><span class="material-symbols-outlined text-violet">verified_user</span></div><div class="kpi-val">${st.user_has_keypair ? "Active" : "Not Set"}</div></div>
      <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Key Fingerprint</span><span class="material-symbols-outlined text-cyan">fingerprint</span></div><div class="kpi-val" style="font-size:15px;font-family:var(--mono);">${esc(st.key_fingerprint || "—")}</div></div>
      <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Workspace Vault</span><span class="material-symbols-outlined ${state.unlockedWdek ? "text-ok" : "text-amber"}">${state.unlockedWdek ? "lock_open" : "lock"}</span></div><div class="kpi-val">${state.unlockedWdek ? "Unlocked" : "Locked"}</div></div>
      <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Server Crypto</span><span class="material-symbols-outlined text-ok">enhanced_encryption</span></div><div class="kpi-val" style="font-size:15px;">AES-256-GCM + Argon2id</div></div>
    `;

    $("secKeyMgmtBody").innerHTML = `
      <p class="muted-sm" style="margin-top:0;">
        Algorithm: <strong>${esc(st.client_zk_cipher)}</strong> (Private key stored non-extractable in IndexedDB).
      </p>
      <div style="display:flex; flex-wrap:wrap; gap:8px;">
        <button id="secGenKeyBtn" class="btn btn-primary btn-sm" type="button">${st.user_has_keypair ? "Rotate Identity Keypair" : "Generate Device Keypair"}</button>
        <button id="secRestoreKeyBtn" class="btn btn-sm" type="button">Restore from Recovery Kit</button>
      </div>
    `;
    $("secGenKeyBtn").addEventListener("click", () => openGenerateKeyDialog(st.user_has_keypair));
    $("secRestoreKeyBtn").addEventListener("click", openRestoreKeyDialog);

    const vault = data.vault_items || [];
    $("secVaultWrap").innerHTML = vault.length
      ? `<table class="data-table"><thead><tr><th>Label</th><th>Type</th><th>Key Ver</th><th>Action</th></tr></thead><tbody>
          ${vault.map((v) => `
            <tr>
              <td><strong>${esc(v.label)}</strong></td>
              <td><span class="badge badge-muted">${esc(v.item_type)}</span></td>
              <td>v${v.key_version}</td>
              <td style="display:flex;gap:6px;">
                <button class="btn btn-sm" data-dec-vault="${esc(v.id)}" type="button">Decrypt</button>
                <button class="btn btn-sm btn-danger" data-del-vault="${esc(v.id)}" type="button" title="Delete vault secret"><span class="material-symbols-outlined">delete</span></button>
              </td>
            </tr>
          `).join("")}
        </tbody></table>`
      : `<div class="empty-state">No zero-knowledge vault secrets yet.</div>`;

    $("secVaultWrap").querySelectorAll("[data-dec-vault]").forEach((b) => b.addEventListener("click", async () => {
      const item = vault.find((x) => x.id === b.dataset.decVault);
      if (!item) return;
      if (!state.unlockedWdek) return toast("Unlock/generate your device keypair first", true);
      try {
        const plain = await window.RustFlowZK.decryptJson(state.unlockedWdek, item.ciphertext, item.iv);
        openDialog(`Decrypted Locally: ${item.label}`, `<p class="muted-sm">Decrypted purely in your browser using AES-256-GCM. Server only holds ciphertext.</p><pre class="code-pre">${esc(JSON.stringify(plain, null, 2))}</pre>`);
      } catch (err) { toast("Decryption failed: " + err.message, true); }
    }));

    $("secVaultWrap").querySelectorAll("[data-del-vault]").forEach((b) => b.addEventListener("click", async () => {
      try { await api(`/api/security/vault/${b.dataset.delVault}`, { method: "DELETE" }); toast("Vault item deleted"); await loadSecurityView(); }
      catch (err) { toast(err.message, true); }
    }));

    const envs = data.envelopes || [];
    $("secEnvelopesWrap").innerHTML = `
      <table class="data-table"><thead><tr><th>Member</th><th>Key Fingerprint</th><th>Envelope</th></tr></thead><tbody>
        ${envs.map((e) => `
          <tr>
            <td><strong>${esc(e.user_name)}</strong><div class="muted-sm">${esc(e.user_email)}</div></td>
            <td><code>${esc(e.key_fingerprint || "No key")}</code></td>
            <td><span class="badge ${e.wrapped_key ? "badge-ok" : "badge-muted"}">${e.wrapped_key ? `Shared v${e.key_version}` : "Pending"}</span></td>
          </tr>
        `).join("")}
      </tbody></table>
    `;

    const sessions = data.sessions || [];
    $("secSessionsWrap").innerHTML = `
      <table class="data-table"><thead><tr><th>Device</th><th>IP</th><th>Created</th><th>Action</th></tr></thead><tbody>
        ${sessions.map((s) => `
          <tr>
            <td><div style="max-width:190px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${esc(s.user_agent)}</div>${s.is_current ? `<span class="badge badge-ok">Current</span>` : ""}</td>
            <td class="muted-sm">${esc(s.ip_hint)}</td>
            <td class="muted-sm">${esc(s.created_at)}</td>
            <td><button class="btn btn-sm btn-danger" data-rev-sess="${esc(s.id)}" ${s.is_current ? "disabled" : ""} type="button">Revoke</button></td>
          </tr>
        `).join("")}
      </tbody></table>
    `;
    $("secSessionsWrap").querySelectorAll("[data-rev-sess]").forEach((b) => b.addEventListener("click", async () => {
      try { await api(`/api/security/sessions/${b.dataset.revSess}`, { method: "DELETE" }); toast("Session revoked"); await loadSecurityView(); }
      catch (err) { toast(err.message, true); }
    }));

    const events = data.events || [];
    $("secEventsWrap").innerHTML = events.length
      ? `<table class="data-table"><thead><tr><th>Event</th><th>Severity</th><th>Actor</th><th>Summary</th><th>Time</th></tr></thead><tbody>
          ${events.map((ev) => `
            <tr>
              <td><code>${esc(ev.event_type)}</code></td>
              <td><span class="badge ${ev.severity === "warn" ? "badge-warn" : "badge-muted"}">${esc(ev.severity)}</span></td>
              <td class="muted-sm">${esc(ev.actor_email)}</td>
              <td>${esc(ev.summary)}</td>
              <td class="muted-sm">${esc(ev.created_at)}</td>
            </tr>
          `).join("")}
        </tbody></table>`
      : `<div class="empty-state">No security audit events yet.</div>`;
  }

  function openGenerateKeyDialog(isRotate) {
    openDialog(isRotate ? "Rotate Zero-Knowledge Keypair" : "Generate Device Identity Keypair", `
      <p class="muted-sm">Your RSA-OAEP-2048 private key is created on your device and locked in IndexedDB (non-extractable). Enter a strong Recovery Passphrase (min 8 chars) to download an encrypted Recovery Kit.</p>
      <div class="form-group"><label class="form-label">Recovery Passphrase</label><input id="zkPassInput" class="input-ctrl full" type="password" placeholder="At least 8 characters" /></div>
      <button id="zkGenGoBtn" class="btn btn-primary btn-block" type="button">${isRotate ? "Rotate Keys & Download Recovery Kit" : "Generate Keys & Download Recovery Kit"}</button>
    `);
    $("zkGenGoBtn").addEventListener("click", async () => {
      const pass = $("zkPassInput").value || "";
      if (pass.length < 8) return toast("Recovery passphrase must be at least 8 characters", true);
      try {
        const { publicKeyB64, recoveryBundle } = await window.RustFlowZK.generateAndStoreIdentityKeypair(state.user.id, pass);
        const reg = await api("/api/security/public-key", { method: "POST", body: JSON.stringify({ public_key: publicKeyB64, rotated: isRotate }) });
        state.user.public_key = reg.public_key;
        state.user.key_fingerprint = reg.key_fingerprint;

        // Generate/rotate Workspace Data Key & wrap for authorized members
        const sec = await api("/api/security/overview");
        const wdek = await window.RustFlowZK.generateWorkspaceDataKey();
        state.unlockedWdek = wdek;
        const nextVer = (sec.encryption_status.workspace_zk_version || 0) + (isRotate ? 1 : 0);
        const members = (sec.envelopes || []).map((e) => e.user_id === state.user.id ? { ...e, public_key: publicKeyB64 } : e);
        const envelopes = await window.RustFlowZK.wrapWorkspaceKeyForMembers(wdek, members);
        await api("/api/security/envelopes", { method: "POST", body: JSON.stringify({ key_version: Math.max(1, nextVer), envelopes }) });

        if (recoveryBundle) {
          const blob = new Blob([JSON.stringify(recoveryBundle, null, 2)], { type: "application/json" });
          const a = document.createElement("a");
          a.href = URL.createObjectURL(blob);
          a.download = `rustflow-recovery-${reg.key_fingerprint}.rfkey.json`;
          a.click();
        }
        closeDialog();
        toast("Zero-Knowledge keypair active & recovery kit downloaded");
        await loadSecurityView();
      } catch (err) { toast(err.message, true); }
    });
  }

  function openRestoreKeyDialog() {
    openDialog("Restore Keypair from Recovery Kit", `
      <div class="form-group"><label class="form-label">Select .rfkey.json File</label><input id="zkRecFile" class="input-ctrl full" type="file" accept=".json" /></div>
      <div class="form-group"><label class="form-label">Recovery Passphrase</label><input id="zkRecPass" class="input-ctrl full" type="password" /></div>
      <button id="zkRecGoBtn" class="btn btn-primary btn-block" type="button">Restore Private Key to Device</button>
    `);
    $("zkRecGoBtn").addEventListener("click", async () => {
      const file = $("zkRecFile").files?.[0];
      if (!file) return toast("Select a recovery kit JSON file", true);
      try {
        const bundle = JSON.parse(await file.text());
        const pubB64 = await window.RustFlowZK.restoreIdentityFromBackup(state.user.id, bundle, $("zkRecPass").value || "");
        await api("/api/security/public-key", { method: "POST", body: JSON.stringify({ public_key: pubB64, rotated: false }) });
        await tryUnlockWorkspaceKeySilently();
        closeDialog();
        toast("Private key restored locally to IndexedDB");
        await loadSecurityView();
      } catch (err) { toast("Restore failed: " + err.message, true); }
    });
  }

  function openEncryptVaultDialog() {
    if (!state.unlockedWdek) return toast("Generate or restore your device keypair first", true);
    openDialog("Encrypt Secret in Zero-Knowledge Vault", `
      <p class="muted-sm">Encrypted client-side with AES-256-GCM before leaving your browser.</p>
      <div class="form-group"><label class="form-label">Label</label><input id="zkVLabel" class="input-ctrl full" placeholder="Stripe Production Key" /></div>
      <div class="form-group"><label class="form-label">Type</label><select id="zkVType" class="input-ctrl full"><option value="secret">API Secret</option><option value="note">Private Note</option><option value="payload">Private Payload</option></select></div>
      <div class="form-group"><label class="form-label">Secret JSON or Text</label><textarea id="zkVData" class="code-textarea">{"token":"sk_live_..."}</textarea></div>
      <button id="zkVSaveBtn" class="btn btn-primary btn-block" type="button">Encrypt &amp; Upload Ciphertext</button>
    `);
    $("zkVSaveBtn").addEventListener("click", async () => {
      try {
        let obj;
        try { obj = JSON.parse($("zkVData").value); } catch { obj = { value: $("zkVData").value }; }
        const { ciphertext, iv } = await window.RustFlowZK.encryptJson(state.unlockedWdek, obj);
        const ver = state.securityData?.encryption_status?.workspace_zk_version || 1;
        await api("/api/security/vault", {
          method: "POST",
          body: JSON.stringify({ label: $("zkVLabel").value, item_type: $("zkVType").value, key_version: ver, ciphertext, iv }),
        });
        closeDialog();
        toast("Encrypted & stored in Zero-Knowledge Vault");
        await loadSecurityView();
      } catch (err) { toast(err.message, true); }
    });
  }

  // ---------------- BILLING & ADMIN ----------------
  async function loadBillingView() {
    const [data, plans] = await Promise.all([api("/api/billing/status"), api("/api/plans")]);
    state.billingData = data; state.publicPlans = plans;
    state.plan = data.plan; state.subscription = data.subscription; state.usage = data.usage;
    renderSidebar();
    const p = data.plan, s = data.subscription, u = data.usage;

    $("billingCurrentCard").innerHTML = `
      <div class="panel-card-head">
        <h3>Current Subscription: ${esc(p.name)} (${esc(s.billing_cycle)})</h3>
        <span class="badge ${s.cancel_at_period_end ? "badge-warn" : "badge-ok"}">${s.cancel_at_period_end ? "Cancels at period end" : esc(s.status)}</span>
      </div>
      <div class="card-pad" style="display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:12px;">
        <div>
          <div style="font-weight:700;">${esc(p.tagline)}</div>
          <div class="muted-sm">Period: ${esc(s.current_period_start)} &rarr; ${esc(s.current_period_end)} ${s.payment_method_last4 ? `· ${esc(s.payment_brand || "Card")} •••• ${esc(s.payment_method_last4)}` : ""}</div>
        </div>
        <div style="display:flex;gap:8px;flex-wrap:wrap;">
          ${p.id !== "free" && !s.cancel_at_period_end ? `<button id="billCancelBtn" class="btn btn-sm btn-danger" type="button">Cancel Subscription</button>` : ""}
          ${s.cancel_at_period_end ? `<button id="billResumeBtn" class="btn btn-sm" type="button">Resume</button>` : ""}
          ${p.id !== "free" ? `<button id="billRenewBtn" class="btn btn-sm" type="button">Renew Now</button>` : ""}
        </div>
      </div>
    `;
    if ($("billCancelBtn")) $("billCancelBtn").addEventListener("click", async () => { try { await api("/api/billing/cancel", { method: "POST" }); toast("Set to cancel at period end"); await loadBillingView(); } catch (err) { toast(err.message, true); } });
    if ($("billResumeBtn")) $("billResumeBtn").addEventListener("click", async () => { try { await api("/api/billing/resume", { method: "POST" }); toast("Resumed"); await loadBillingView(); } catch (err) { toast(err.message, true); } });
    if ($("billRenewBtn")) $("billRenewBtn").addEventListener("click", async () => { try { await api("/api/billing/renew", { method: "POST" }); toast("Renewed & invoice created"); await loadBillingView(); } catch (err) { toast(err.message, true); } });

    $("billingUsageGrid").innerHTML = `
      <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Active Workflows</span><span class="material-symbols-outlined text-violet">account_tree</span></div><div class="kpi-val">${u.active_workflows} / ${p.max_active_workflows}</div></div>
      <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Monthly Runs</span><span class="material-symbols-outlined text-cyan">play_circle</span></div><div class="kpi-val">${Number(u.executions_count).toLocaleString()} / ${Number(p.max_monthly_executions).toLocaleString()}</div></div>
      <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Team Members</span><span class="material-symbols-outlined text-amber">group</span></div><div class="kpi-val">${u.team_members} / ${p.max_team_members}</div></div>
      <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Log Retention</span><span class="material-symbols-outlined text-ok">history</span></div><div class="kpi-val">${p.retention_days} days</div></div>
    `;

    $("billingPlansGrid").innerHTML = plans.map((pl) => {
      const isCur = pl.id === p.id;
      const price = state.billingCycle === "annual" ? Math.round(pl.price_annual_cents / 12) : pl.price_monthly_cents;
      return `
        <div class="plan-card ${isCur ? "current-plan" : pl.id === "pro" ? "popular" : ""}">
          <div>
            <div style="display:flex;justify-content:space-between;align-items:center;"><strong>${esc(pl.name)}</strong>${isCur ? `<span class="badge badge-ok">Current</span>` : ""}</div>
            <div class="plan-price">${fmtUsd(price)} <span>/ mo</span></div>
            <div class="muted-sm">${esc(pl.tagline)}</div>
            ${renderPlanFeaturesList(pl)}
          </div>
          <button class="btn ${isCur ? "" : "btn-primary"} btn-block" data-select-plan="${esc(pl.id)}" ${isCur && s.billing_cycle === state.billingCycle ? "disabled" : ""} type="button">
            ${isCur && s.billing_cycle === state.billingCycle ? "Active Plan" : pl.price_monthly_cents < p.price_monthly_cents ? `Downgrade to ${esc(pl.name)}` : `Upgrade to ${esc(pl.name)}`}
          </button>
        </div>
      `;
    }).join("");
    $("billingPlansGrid").querySelectorAll("[data-select-plan]").forEach((b) => b.addEventListener("click", () => openCheckoutModal(b.dataset.selectPlan)));

    const invs = data.invoices || [];
    $("billingInvoicesWrap").innerHTML = invs.length
      ? `<table class="data-table"><thead><tr><th>Invoice</th><th>Description</th><th>Cycle</th><th>Amount</th><th>Method</th><th>Status</th><th>Date</th></tr></thead><tbody>${invs.map((inv) => `<tr><td><code>${esc(inv.invoice_number)}</code></td><td>${esc(inv.description)}</td><td>${esc(inv.billing_cycle)}</td><td><strong>${fmtUsd(inv.amount_cents)}</strong></td><td>${esc(inv.payment_method)}</td><td><span class="badge badge-paid">${esc(inv.status)}</span></td><td class="muted-sm">${esc(inv.created_at)}</td></tr>`).join("")}</tbody></table>`
      : `<div class="empty-state">No invoices yet.</div>`;
  }

  function openCheckoutModal(planId) {
    const plan = state.publicPlans.find((x) => x.id === planId); if (!plan) return;
    const cycle = state.billingCycle, amount = cycle === "annual" ? plan.price_annual_cents : plan.price_monthly_cents;
    openDialog(`Checkout: ${plan.name} (${cycle})`, `
      <div style="margin-bottom:14px;padding:12px;background:var(--surface-2);border:1px solid var(--border);border-radius:8px;">
        <div style="display:flex;justify-content:space-between;font-weight:700;"><span>RustFlow ${esc(plan.name)} (${esc(cycle)})</span><span>${fmtUsd(amount)}</span></div>
      </div>
      ${amount > 0 ? `
        <div class="form-group"><label class="form-label">Cardholder Name</label><input id="chkName" class="input-ctrl full" value="${esc(state.user?.name || "")}" /></div>
        <div class="form-group"><label class="form-label"><span>Card Number</span><span class="muted-sm">Test: 4242 4242 4242 4242</span></label><input id="chkCard" class="input-ctrl full" value="4242424242424242" /></div>
        <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px;">
          <div class="form-group"><label class="form-label">Expiry</label><input id="chkExp" class="input-ctrl full" value="12/29" /></div>
          <div class="form-group"><label class="form-label">CVC</label><input id="chkCvc" class="input-ctrl full" value="424" /></div>
        </div>
      ` : `<p class="muted-sm">Downgrading to Free deactivates excess active workflows beyond ${plan.max_active_workflows}.</p>`}
      <button id="chkPayBtn" class="btn btn-primary btn-block" type="button">${amount > 0 ? `Pay ${fmtUsd(amount)} & Activate` : "Confirm Downgrade"}</button>
    `);
    $("chkPayBtn").addEventListener("click", async () => {
      try {
        const res = await api("/api/billing/checkout", { method: "POST", body: JSON.stringify({ plan_id: plan.id, billing_cycle: cycle, card_name: $("chkName")?.value || "", card_number: $("chkCard")?.value || "", card_exp: $("chkExp")?.value || "", card_cvc: $("chkCvc")?.value || "" }) });
        closeDialog(); toast(`Switched to ${res.plan.name} (Invoice ${res.invoice.invoice_number})`); await loadBillingView();
      } catch (err) { toast(err.message, true); }
    });
  }

  async function loadAdminView() {
    try {
      const data = await api("/api/admin/overview");
      state.adminData = data;
      const a = data.analytics;
      $("adminKpiGrid").innerHTML = `
        <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">MRR / ARR</span><span class="material-symbols-outlined text-violet">trending_up</span></div><div class="kpi-val">${fmtUsd(a.mrr_cents)} / ${fmtUsd(a.arr_cents)}</div></div>
        <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Total Revenue</span><span class="material-symbols-outlined text-ok">payments</span></div><div class="kpi-val">${fmtUsd(a.total_revenue_cents)}</div></div>
        <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Users / Workspaces</span><span class="material-symbols-outlined text-cyan">group</span></div><div class="kpi-val">${a.total_users} / ${a.total_workspaces}</div></div>
        <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Active Workflows</span><span class="material-symbols-outlined text-amber">account_tree</span></div><div class="kpi-val">${a.active_workflows} / ${a.total_workflows}</div></div>
        <div class="kpi-card"><div class="kpi-top"><span class="kpi-label">Monthly Runs</span><span class="material-symbols-outlined text-cyan">bolt</span></div><div class="kpi-val">${a.monthly_executions}</div></div>
      `;
      $("adminAccountsWrap").innerHTML = `<table class="data-table"><thead><tr><th>Workspace</th><th>Owner</th><th>Plan</th><th>Usage</th><th>Status</th><th>Action</th></tr></thead><tbody>${data.accounts.map((acc) => `<tr><td><strong>${esc(acc.workspace_name)}</strong></td><td>${esc(acc.owner_email || "—")}</td><td><select class="input-ctrl" style="height:28px;" data-adm-plan="${esc(acc.workspace_id)}">${data.plans.map((p) => `<option value="${esc(p.id)}" ${p.id === acc.plan_id ? "selected" : ""}>${esc(p.name)}</option>`).join("")}</select></td><td>${acc.executions_this_month} runs</td><td><span class="badge ${acc.workspace_suspended ? "badge-error" : "badge-ok"}">${acc.workspace_suspended ? "Suspended" : "Active"}</span></td><td><button class="btn btn-sm ${acc.workspace_suspended ? "" : "btn-danger"}" data-adm-suspend="${esc(acc.workspace_id)}" data-next="${!acc.workspace_suspended}" type="button">${acc.workspace_suspended ? "Restore" : "Suspend"}</button></td></tr>`).join("")}</tbody></table>`;
      $("adminAccountsWrap").querySelectorAll("[data-adm-plan]").forEach((sel) => sel.addEventListener("change", async () => { try { await api(`/api/admin/workspaces/${sel.dataset.admPlan}/plan`, { method: "POST", body: JSON.stringify({ plan_id: sel.value }) }); toast("Updated plan"); await loadAdminView(); } catch (err) { toast(err.message, true); } }));
      $("adminAccountsWrap").querySelectorAll("[data-adm-suspend]").forEach((b) => b.addEventListener("click", async () => { try { await api(`/api/admin/workspaces/${b.dataset.admSuspend}/suspend`, { method: "POST", body: JSON.stringify({ suspended: b.dataset.next === "true" }) }); toast("Updated account status"); await loadAdminView(); } catch (err) { toast(err.message, true); } }));
      $("adminPlansWrap").innerHTML = `<table class="data-table"><thead><tr><th>ID</th><th>Name</th><th>Monthly / Annual</th><th>Active WF</th><th>Runs</th><th>Retention</th><th>Members</th><th>Action</th></tr></thead><tbody>${data.plans.map((pl) => `<tr><td><code>${esc(pl.id)}</code></td><td><strong>${esc(pl.name)}</strong></td><td>${fmtUsd(pl.price_monthly_cents)} / ${fmtUsd(pl.price_annual_cents)}</td><td>${pl.max_active_workflows}</td><td>${Number(pl.max_monthly_executions).toLocaleString()}</td><td>${pl.retention_days}d</td><td>${pl.max_team_members}</td><td><button class="btn btn-sm" data-adm-edit-plan="${esc(pl.id)}" type="button">Edit</button></td></tr>`).join("")}</tbody></table>`;
      $("adminPlansWrap").querySelectorAll("[data-adm-edit-plan]").forEach((b) => b.addEventListener("click", () => openAdminPlanModal(data.plans.find((x) => x.id === b.dataset.admEditPlan))));
      $("adminInvoicesWrap").innerHTML = data.invoices.length ? `<table class="data-table"><thead><tr><th>Invoice</th><th>Plan</th><th>Cycle</th><th>Amount</th><th>Method</th><th>Date</th></tr></thead><tbody>${data.invoices.map((inv) => `<tr><td><code>${esc(inv.invoice_number)}</code></td><td>${esc(inv.plan_id)}</td><td>${esc(inv.billing_cycle)}</td><td><strong>${fmtUsd(inv.amount_cents)}</strong></td><td>${esc(inv.payment_method)}</td><td class="muted-sm">${esc(inv.created_at)}</td></tr>`).join("")}</tbody></table>` : `<div class="empty-state">No invoices yet.</div>`;
    } catch (err) { toast(err.message, true); }
  }

  function openAdminPlanModal(plan = null) {
    const p = plan || { id: "", name: "", tagline: "", price_monthly_cents: 0, price_annual_cents: 0, max_active_workflows: 10, max_monthly_executions: 5000, retention_days: 30, max_team_members: 5, features: { ai_nodes: true, schedules: true, advanced_nodes: true }, is_public: true, sort_order: 10 };
    openDialog(plan ? `Edit Plan: ${plan.name}` : "Create Plan", `
      <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px;"><div class="form-group"><label class="form-label">ID</label><input id="apId" class="input-ctrl full" value="${esc(p.id)}" ${plan ? "readonly" : ""} /></div><div class="form-group"><label class="form-label">Name</label><input id="apName" class="input-ctrl full" value="${esc(p.name)}" /></div></div>
      <div class="form-group"><label class="form-label">Tagline</label><input id="apTag" class="input-ctrl full" value="${esc(p.tagline)}" /></div>
      <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px;">
        <div class="form-group"><label class="form-label">Monthly (cents)</label><input id="apPm" class="input-ctrl full" type="number" value="${p.price_monthly_cents}" /></div>
        <div class="form-group"><label class="form-label">Annual (cents)</label><input id="apPa" class="input-ctrl full" type="number" value="${p.price_annual_cents}" /></div>
        <div class="form-group"><label class="form-label">Max Active WF</label><input id="apWf" class="input-ctrl full" type="number" value="${p.max_active_workflows}" /></div>
        <div class="form-group"><label class="form-label">Max Monthly Runs</label><input id="apEx" class="input-ctrl full" type="number" value="${p.max_monthly_executions}" /></div>
        <div class="form-group"><label class="form-label">Retention (days)</label><input id="apRet" class="input-ctrl full" type="number" value="${p.retention_days}" /></div>
        <div class="form-group"><label class="form-label">Max Team</label><input id="apTm" class="input-ctrl full" type="number" value="${p.max_team_members}" /></div>
      </div>
      <div class="form-group"><label class="form-label">Features JSON</label><textarea id="apFeat" class="code-textarea">${esc(JSON.stringify(p.features || {}, null, 2))}</textarea></div>
      <button id="apSaveBtn" class="btn btn-primary btn-block" type="button">Save Plan</button>
    `);
    $("apSaveBtn").addEventListener("click", async () => {
      try {
        await api("/api/admin/plans", { method: "POST", body: JSON.stringify({ id: $("apId").value, name: $("apName").value, tagline: $("apTag").value, price_monthly_cents: Number($("apPm").value) || 0, price_annual_cents: Number($("apPa").value) || 0, max_active_workflows: Number($("apWf").value) || 1, max_monthly_executions: Number($("apEx").value) || 100, retention_days: Number($("apRet").value) || 7, max_team_members: Number($("apTm").value) || 1, features: JSON.parse($("apFeat").value || "{}"), is_public: true, sort_order: p.sort_order || 10 }) });
        closeDialog(); toast("Plan saved"); await loadAdminView();
      } catch (err) { toast(err.message, true); }
    });
  }

  // ---------------- WORKFLOWS & EDITOR ----------------
  async function loadWorkflowsView() { state.workflows = await api("/api/workflows"); renderWorkflowsTable(); }
  function renderWorkflowsTable() {
    const q = ($("wfSearchInput").value || "").trim().toLowerCase(), filter = $("wfFilterStatus").value;
    const rows = state.workflows.filter((w) => {
      if (filter === "active" && !w.active) return false;
      if (filter === "inactive" && w.active) return false;
      return !q || w.name.toLowerCase().includes(q) || (Array.isArray(w.tags) ? w.tags.join(" ").toLowerCase().includes(q) : false);
    });
    if (!rows.length) { $("workflowsTableWrap").innerHTML = `<div class="empty-state">No workflows found.</div>`; return; }
    $("workflowsTableWrap").innerHTML = `<table class="data-table"><thead><tr><th>Name</th><th>Tags</th><th>Active</th><th>Nodes</th><th>Updated</th><th>Actions</th></tr></thead><tbody>${rows.map((w) => `<tr><td><strong style="cursor:pointer;color:var(--cyan)" data-edit-wf="${esc(w.id)}">${esc(w.name)}</strong></td><td>${(Array.isArray(w.tags) ? w.tags : []).map((t) => `<span class="badge badge-muted">${esc(t)}</span>`).join(" ")}</td><td><label class="active-switch"><input type="checkbox" data-toggle-wf="${esc(w.id)}" ${w.active ? "checked" : ""} /><span class="switch-track"></span></label></td><td>${Array.isArray(w.nodes) ? w.nodes.length : 0}</td><td class="muted-sm">${esc(w.updated_at)}</td><td style="display:flex;gap:6px;"><button class="btn btn-sm" data-edit-wf="${esc(w.id)}" type="button">Edit</button><button class="btn btn-sm" data-dup-wf="${esc(w.id)}" type="button">Duplicate</button><button class="btn btn-sm btn-danger" data-del-wf="${esc(w.id)}" type="button">Delete</button></td></tr>`).join("")}</tbody></table>`;
    $("workflowsTableWrap").querySelectorAll("[data-edit-wf]").forEach((el) => el.addEventListener("click", () => openWorkflowInEditor(el.dataset.editWf)));
    $("workflowsTableWrap").querySelectorAll("[data-toggle-wf]").forEach((chk) => chk.addEventListener("change", async () => { try { await api(`/api/workflows/${chk.dataset.toggleWf}/toggle`, { method: "POST", body: JSON.stringify({ active: chk.checked }) }); toast(chk.checked ? "Activated" : "Deactivated"); await loadWorkflowsView(); } catch (err) { chk.checked = !chk.checked; toast(err.message, true); } }));
    $("workflowsTableWrap").querySelectorAll("[data-dup-wf]").forEach((b) => b.addEventListener("click", async () => { const s = state.workflows.find((w) => w.id === b.dataset.dupWf); if (!s) return; try { await api("/api/workflows", { method: "POST", body: JSON.stringify({ name: `${s.name} (Copy)`, description: s.description || "", tags: s.tags || [], active: false, nodes: s.nodes || [], connections: s.connections || [], settings: s.settings || {} }) }); toast("Duplicated"); await loadWorkflowsView(); } catch (err) { toast(err.message, true); } }));
    $("workflowsTableWrap").querySelectorAll("[data-del-wf]").forEach((b) => b.addEventListener("click", async () => { if (!confirm("Delete workflow?")) return; try { await api(`/api/workflows/${b.dataset.delWf}`, { method: "DELETE" }); toast("Deleted"); await loadWorkflowsView(); } catch (err) { toast(err.message, true); } }));
  }

  function startNewWorkflowInEditor() {
    const tId = genId("node"), sId = genId("node");
    Object.assign(state.editor, {
      id: null, name: "New Automation", description: "", tags: ["automation"], active: false, version: 1,
      nodes: [{ id: tId, type: "webhook_trigger", name: "Webhook Trigger", x: 120, y: 180, disabled: false, notes: "", config: {} }, { id: sId, type: "set_json", name: "Set Fields", x: 420, y: 180, disabled: false, notes: "", config: { mode: "merge", fields: { status: "ok", trace: "{{$uuid}}" } } }],
      connections: [{ id: genId("edge"), from: tId, from_port: "main", to: sId }],
      stickyNotes: [], settings: {}, dirty: true, selectedNodeId: null, selectedWireId: null, modalNodeId: null, activeRun: null, liveNodeStates: new Map(), runHistory: [], undoStack: [], redoStack: [],
    });
    switchView("editor");
  }

  async function openWorkflowInEditor(wfId) {
    if (!state.workflows.length) state.workflows = await api("/api/workflows");
    const wf = state.workflows.find((w) => w.id === wfId); if (!wf) return toast("Workflow not found", true);
    const nodes = structuredClone(Array.isArray(wf.nodes) ? wf.nodes : []);
    const connections = structuredClone(Array.isArray(wf.connections) ? wf.connections : []);
    const stickyNotes = structuredClone(Array.isArray(wf.sticky_notes) ? wf.sticky_notes : []);
    if (nodes.length && nodes.every((n) => !n.x && !n.y)) nodes.forEach((n, i) => { n.x = 100 + i * 290; n.y = 180; });
    if (!connections.length && nodes.length > 1) for (let i = 0; i < nodes.length - 1; i++) connections.push({ id: genId("edge"), from: nodes[i].id, from_port: "main", to: nodes[i + 1].id });
    Object.assign(state.editor, { id: wf.id, name: wf.name, description: wf.description || "", tags: Array.isArray(wf.tags) ? wf.tags : [], active: Boolean(wf.active), version: wf.version || 1, nodes, connections, stickyNotes, settings: wf.settings || {}, dirty: false, selectedNodeId: null, selectedWireId: null, modalNodeId: null, activeRun: null, liveNodeStates: new Map(), undoStack: [], redoStack: [] });
    await switchView("editor");
    await loadEditorRunHistory();
  }

  function pushUndo() { state.editor.undoStack.push(JSON.stringify({ nodes: state.editor.nodes, connections: state.editor.connections })); if (state.editor.undoStack.length > 40) state.editor.undoStack.shift(); state.editor.redoStack = []; markEditorDirty(); }
  function undoEditor() { if (!state.editor.undoStack.length) return; state.editor.redoStack.push(JSON.stringify({ nodes: state.editor.nodes, connections: state.editor.connections })); const p = JSON.parse(state.editor.undoStack.pop()); state.editor.nodes = p.nodes; state.editor.connections = p.connections; markEditorDirty(); renderEditorCanvas(); }
  function redoEditor() { if (!state.editor.redoStack.length) return; state.editor.undoStack.push(JSON.stringify({ nodes: state.editor.nodes, connections: state.editor.connections })); const n = JSON.parse(state.editor.redoStack.pop()); state.editor.nodes = n.nodes; state.editor.connections = n.connections; markEditorDirty(); renderEditorCanvas(); }
  function markEditorDirty(flag = true) { state.editor.dirty = flag; $("editorDirtyBadge").classList.toggle("hidden", !flag); }

  function getOutputsForNode(node) {
    const def = NODE_DEFS[node.type];
    if (!def) return [{ id: "main", label: "" }];
    if (node.type === "switch") {
      const cases = Array.isArray(node.config?.cases) ? node.config.cases : [];
      return [...cases.map((c, idx) => ({ id: `case_${idx}`, label: String(c?.value ?? idx).slice(0, 7) })), { id: "default", label: "DEF" }];
    }
    return def.outputs;
  }

  function summarizeNode(node) {
    const cfg = node.config || {};
    switch (node.type) {
      case "webhook_trigger": return state.editor.id ? `/webhook/${state.editor.id.slice(0, 8)}...` : "POST /webhook/<id>";
      case "schedule_trigger": return `Every ${cfg.interval_seconds ?? 60}s`;
      case "manual_trigger": return "Click Execute";
      case "event_trigger": return `On "${cfg.event_name || "?"}"`;
      case "http_request": return `${cfg.method || "GET"} ${cfg.url || ""}`;
      case "set_json": return `${cfg.mode || "merge"} (${Object.keys(cfg.fields || {}).length} fields)`;
      case "code_transform": return `${cfg.operation || "pick"}`;
      case "if_condition": return `${cfg.field || "?"} ${cfg.operator || "equals"}`;
      case "switch": return `Switch ${cfg.field || "?"}`;
      case "loop_items": return `Loop ${cfg.items_path || "items"} (x${cfg.batch_size || 1})`;
      case "delay": return `Wait ${cfg.ms ?? 500}ms`;
      case "filter_sort": return `Filter ${cfg.items_path || "items"}`;
      case "split_out": return `Split ${cfg.field || "items"}`;
      case "wait_approval": return cfg.title || "Approval Gate";
      case "sub_workflow": return cfg.workflow_id ? `Call ${cfg.workflow_id.slice(0, 8)}...` : "Select workflow";
      case "integration_action": return `${cfg.integration_id || "app"} · ${cfg.operation_id || "action"}`;
      case "vector_memory": return `${cfg.operation || "query"} (${cfg.namespace || "default"})`;
      case "mcp_client": return `MCP ${cfg.tool_name || "tool"}`;
      case "data_table": return `${cfg.operation || "list"} -> ${cfg.table_name || "?"}`;
      case "ai_agent":
      case "llm_chat": return `${cfg.provider || "openai"} / ${cfg.model || "default"}`;
      case "emit_event": return `Emit "${cfg.event_name || "?"}"`;
      case "webhook_forward": return `POST ${cfg.url || ""}`;
      case "log": return cfg.message || "Log JSON";
      default: return node.type;
    }
  }
  function glyphClass(cat) { return cat === "Trigger" ? "g-trigger" : cat === "Flow" ? "g-flow" : cat === "Data" ? "g-data" : cat === "AI" ? "g-ai" : cat === "Integrations" ? "g-integ" : "g-core"; }

  function updateCanvasTransform() {
    const ed = state.editor;
    $("canvasStage").style.transform = `translate(${ed.panX}px, ${ed.panY}px) scale(${ed.zoom})`;
    const step = 22 * ed.zoom;
    $("canvasViewport").style.backgroundSize = `${step}px ${step}px`;
    $("canvasViewport").style.backgroundPosition = `${ed.panX}px ${ed.panY}px`;
    $("zoomReadout").textContent = `${Math.round(ed.zoom * 100)}%`;
    renderMinimap();
  }

  function renderMinimap() {
    const svg = $("minimapSvg");
    if (!svg) return;
    const nodes = state.editor.nodes;
    if (!nodes.length) { svg.innerHTML = ""; return; }
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    nodes.forEach((n) => { minX = Math.min(minX, n.x); minY = Math.min(minY, n.y); maxX = Math.max(maxX, n.x + 220); maxY = Math.max(maxY, n.y + 90); });
    const pad = 80;
    minX -= pad; minY -= pad; maxX += pad; maxY += pad;
    const scale = Math.min(160 / Math.max(1, maxX - minX), 100 / Math.max(1, maxY - minY));
    const recs = nodes.map((n) => {
      const rx = (n.x - minX) * scale, ry = (n.y - minY) * scale * 0.58;
      const fill = n.id === state.editor.selectedNodeId ? "#22D3EE" : "#8B5CF6";
      return `<rect x="${rx}" y="${ry}" width="${Math.max(8, 224 * scale)}" height="${Math.max(5, 42 * scale)}" rx="2" fill="${fill}" opacity="0.88"></rect>`;
    }).join("");
    svg.innerHTML = recs;
  }

  function renderEditorAll() {
    const ed = state.editor;
    $("editorNameInput").value = ed.name;
    $("editorTagsInput").value = ed.tags.join(", ");
    $("editorActiveToggle").checked = ed.active;
    $("editorActiveLabel").textContent = ed.active ? "Active" : "Inactive";
    if ($("editorLiveStatusDot")) $("editorLiveStatusDot").classList.toggle("active", ed.active);
    if ($("editorVersionPill")) $("editorVersionPill").textContent = `v${ed.version || 1}`;
    $("editorDirtyBadge").classList.toggle("hidden", !ed.dirty);
    $("undoBtn").disabled = !ed.undoStack.length;
    $("redoBtn").disabled = !ed.redoStack.length;
    $("copyWebhookBtn").disabled = !ed.id;
    renderNodeLibrary();
    renderEditorCanvas();
    renderEditorBottomDrawer();
    renderRightInspector();
  }

  function renderEditorCanvas() {
    updateCanvasTransform();
    renderStickyNotes();
    renderEditorNodes();
    renderEditorWires();
    renderMinimap();
    $("emptyCanvasHint").classList.toggle("hidden", state.editor.nodes.length > 0);
  }

  function renderStickyNotes() {
    const layer = $("stickyNotesLayer");
    if (!layer) return;
    layer.innerHTML = "";
    (state.editor.stickyNotes || []).forEach((note) => {
      const box = document.createElement("div");
      box.className = "sticky-note-card";
      box.style.left = `${note.x || 120}px`;
      box.style.top = `${note.y || 60}px`;
      box.innerHTML = `
        <div class="sticky-note-head">
          <span style="display:inline-flex;align-items:center;gap:4px;"><span class="material-symbols-outlined" style="font-size:14px;">sticky_note_2</span> Note</span>
          <button class="mini-act del" type="button" title="Delete note"><span class="material-symbols-outlined">close</span></button>
        </div>
        <textarea class="sticky-note-text" placeholder="Write workflow note...">${esc(note.text || "")}</textarea>
      `;
      box.querySelector(".del").addEventListener("click", (e) => {
        e.stopPropagation();
        state.editor.stickyNotes = state.editor.stickyNotes.filter((n) => n.id !== note.id);
        markEditorDirty();
        renderStickyNotes();
      });
      box.querySelector("textarea").addEventListener("input", (e) => { note.text = e.target.value; markEditorDirty(); });
      box.addEventListener("pointerdown", (e) => {
        if (e.target.closest("textarea,button")) return;
        e.stopPropagation();
        const sx = e.clientX, sy = e.clientY, ox = note.x || 120, oy = note.y || 60;
        const onMove = (ev) => {
          note.x = Math.round(ox + (ev.clientX - sx) / state.editor.zoom);
          note.y = Math.round(oy + (ev.clientY - sy) / state.editor.zoom);
          box.style.left = `${note.x}px`; box.style.top = `${note.y}px`;
          markEditorDirty();
        };
        const onUp = () => { window.removeEventListener("pointermove", onMove); window.removeEventListener("pointerup", onUp); };
        window.addEventListener("pointermove", onMove); window.addEventListener("pointerup", onUp);
      });
      layer.appendChild(box);
    });
  }

  function renderEditorNodes() {
    const ed = state.editor, layer = $("nodesLayer");
    layer.innerHTML = "";
    const stepMap = new Map();
    if (ed.activeRun?.steps) ed.activeRun.steps.forEach((s) => stepMap.set(s.node_id, s));
    ed.liveNodeStates.forEach((v, k) => stepMap.set(k, v));

    ed.nodes.forEach((node) => {
      const def = NODE_DEFS[node.type] || NODE_DEFS.log;
      const step = stepMap.get(node.id);
      const outs = getOutputsForNode(node);

      const card = document.createElement("div");
      card.className = `graph-node cat-${def.cat}`;
      if (!def.hasInput) card.classList.add("trigger-node");
      if (node.disabled) card.classList.add("disabled-node");
      if (node.id === ed.selectedNodeId) card.classList.add("selected");
      if (step) card.classList.add(`run-${step.status}`);
      card.style.left = `${node.x}px`; card.style.top = `${node.y}px`; card.dataset.nodeId = node.id;

      const outsHtml = outs.map((p) => `<div class="port-out-wrap">${p.label ? `<span class="port-tag ${esc(p.id)}">${esc(p.label)}</span>` : ""}<div class="port-out" data-port-out="${esc(node.id)}" data-port-name="${esc(p.id)}"></div><button class="port-quick-add" type="button" data-quick-add="${esc(node.id)}" data-quick-port="${esc(p.id)}">+</button></div>`).join("");
      const runFooter = step ? `<div class="node-run-footer"><span class="badge badge-${esc(step.status)}">${esc(step.status)}${step.branch ? ` · ${esc(step.branch)}` : ""}</span><span>${step.duration_ms ?? 0}ms</span></div>` : "";

      card.innerHTML = `
        <div class="node-float-actions">
          <button class="mini-act" type="button" data-act="open" title="Inspect node"><span class="material-symbols-outlined">edit</span></button>
          <button class="mini-act" type="button" data-act="toggle" title="${node.disabled ? "Enable" : "Disable"}"><span class="material-symbols-outlined">${node.disabled ? "play_arrow" : "pause"}</span></button>
          <button class="mini-act" type="button" data-act="dup" title="Duplicate"><span class="material-symbols-outlined">content_copy</span></button>
          <button class="mini-act del" type="button" data-act="del" title="Delete"><span class="material-symbols-outlined">delete</span></button>
        </div>
        ${def.hasInput ? `<div class="port-in" data-port-in="${esc(node.id)}"></div>` : ""}
        <div class="ports-out-col">${outsHtml}</div>
        <div class="node-card-inner"><span class="node-glyph ${glyphClass(def.cat)}"><span class="material-symbols-outlined">${esc(def.icon || "extension")}</span></span><div class="node-card-meta"><div class="node-card-title">${esc(node.name || def.label)}</div><div class="node-card-sub">${esc(summarizeNode(node))}</div></div></div>
        ${runFooter}
      `;

      card.addEventListener("pointerdown", (e) => {
        if (e.target.closest(".port-out") || e.target.closest(".port-in") || e.target.closest("button")) return;
        e.stopPropagation();
        ed.selectedNodeId = node.id; ed.selectedWireId = null; renderNodeSelectionClasses(); renderEditorWires(); renderMinimap(); renderRightInspector();
        const sx = e.clientX, sy = e.clientY, ox = node.x, oy = node.y;
        let moved = false;
        const onMove = (ev) => {
          const dx = (ev.clientX - sx) / ed.zoom, dy = (ev.clientY - sy) / ed.zoom;
          if (Math.abs(dx) > 3 || Math.abs(dy) > 3) {
            if (!moved) { pushUndo(); moved = true; }
            node.x = Math.round(ox + dx); node.y = Math.round(oy + dy);
            card.style.left = `${node.x}px`; card.style.top = `${node.y}px`;
            renderEditorWires(); renderMinimap();
          }
        };
        const onUp = () => { window.removeEventListener("pointermove", onMove); window.removeEventListener("pointerup", onUp); };
        window.addEventListener("pointermove", onMove); window.addEventListener("pointerup", onUp);
      });
      card.addEventListener("dblclick", (e) => { if (!e.target.closest("button")) openNodeModal(node.id); });
      card.addEventListener("contextmenu", (e) => { e.preventDefault(); e.stopPropagation(); ed.selectedNodeId = node.id; renderNodeSelectionClasses(); showNodeContextMenu(e.clientX, e.clientY, node.id); });
      card.querySelectorAll("[data-act]").forEach((b) => b.addEventListener("click", (e) => {
        e.stopPropagation();
        if (b.dataset.act === "open") openNodeModal(node.id);
        else if (b.dataset.act === "toggle") toggleDisableNode(node.id);
        else if (b.dataset.act === "dup") duplicateNode(node.id);
        else if (b.dataset.act === "del") deleteNode(node.id);
      }));
      card.querySelectorAll("[data-quick-add]").forEach((b) => b.addEventListener("click", (e) => { e.stopPropagation(); ed.pendingConnect = { from: b.dataset.quickAdd, from_port: b.dataset.quickPort }; openNodeLibraryDrawer(); }));
      card.querySelectorAll("[data-port-out]").forEach((portEl) => portEl.addEventListener("pointerdown", (e) => {
        e.stopPropagation();
        const fromId = portEl.dataset.portOut, fromPort = portEl.dataset.portName || "main", startPt = getPortCenterInStage(portEl);
        ed.wireDraft = { from: fromId, from_port: fromPort, x1: startPt.x, y1: startPt.y, x2: startPt.x, y2: startPt.y };
        const onMove = (ev) => { const pt = clientToStage(ev.clientX, ev.clientY); ed.wireDraft.x2 = pt.x; ed.wireDraft.y2 = pt.y; renderEditorWires(); };
        const onUp = (ev) => {
          window.removeEventListener("pointermove", onMove); window.removeEventListener("pointerup", onUp);
          const targetCard = document.elementFromPoint(ev.clientX, ev.clientY)?.closest(".graph-node");
          if (targetCard) {
            const toId = targetCard.dataset.nodeId, targetNode = ed.nodes.find((n) => n.id === toId);
            if (NODE_DEFS[targetNode?.type]?.hasInput && toId !== fromId && !ed.connections.some((c) => c.from === fromId && c.from_port === fromPort && c.to === toId)) {
              pushUndo(); ed.connections.push({ id: genId("edge"), from: fromId, from_port: fromPort, to: toId });
            }
          }
          ed.wireDraft = null; renderEditorWires();
        };
        window.addEventListener("pointermove", onMove); window.addEventListener("pointerup", onUp);
      }));
      layer.appendChild(card);
    });
  }

  function renderNodeSelectionClasses() { $("nodesLayer").querySelectorAll(".graph-node").forEach((c) => c.classList.toggle("selected", c.dataset.nodeId === state.editor.selectedNodeId)); }
  function clientToStage(cx, cy) { const rect = $("canvasViewport").getBoundingClientRect(); return { x: (cx - rect.left - state.editor.panX) / state.editor.zoom, y: (cy - rect.top - state.editor.panY) / state.editor.zoom }; }
  function getPortCenterInStage(portEl) { const sRect = $("canvasStage").getBoundingClientRect(), pRect = portEl.getBoundingClientRect(); return { x: (pRect.left + pRect.width / 2 - sRect.left) / state.editor.zoom, y: (pRect.top + pRect.height / 2 - sRect.top) / state.editor.zoom }; }
  function bezierPath(x1, y1, x2, y2) { const dx = Math.max(55, Math.abs(x2 - x1) * 0.5); return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`; }

  function renderEditorWires() {
    const ed = state.editor, svg = $("wiresSvg");
    svg.innerHTML = "";
    const stepMap = new Map();
    if (ed.activeRun?.steps) ed.activeRun.steps.forEach((s) => stepMap.set(s.node_id, s));
    ed.connections.forEach((conn) => {
      const outEl = $("nodesLayer").querySelector(`[data-port-out="${CSS.escape(conn.from)}"][data-port-name="${CSS.escape(conn.from_port || "main")}"]`);
      const inEl = $("nodesLayer").querySelector(`[data-port-in="${CSS.escape(conn.to)}"]`);
      if (!outEl || !inEl) return;
      const p1 = getPortCenterInStage(outEl), p2 = getPortCenterInStage(inEl), d = bezierPath(p1.x, p1.y, p2.x, p2.y);
      const fromStep = stepMap.get(conn.from), toStep = stepMap.get(conn.to);
      const activeRun = fromStep && toStep && (!fromStep.branch || fromStep.branch === (conn.from_port || "main"));

      const g = document.createElementNS("http://www.w3.org/2000/svg", "g");
      const vis = document.createElementNS("http://www.w3.org/2000/svg", "path");
      vis.setAttribute("d", d); vis.setAttribute("class", `wire-path ${conn.id === ed.selectedWireId ? "selected" : ""} ${activeRun ? "active-run" : ""}`);
      const hit = document.createElementNS("http://www.w3.org/2000/svg", "path");
      hit.setAttribute("d", d); hit.setAttribute("class", "wire-hit");
      hit.addEventListener("click", (e) => { e.stopPropagation(); ed.selectedWireId = conn.id; ed.selectedNodeId = null; renderNodeSelectionClasses(); renderEditorWires(); });
      g.appendChild(vis); g.appendChild(hit);
      if (conn.id === ed.selectedWireId) {
        const mx = (p1.x + p2.x) / 2, my = (p1.y + p2.y) / 2;
        g.appendChild(makeSvgButton(mx - 12, my, "+", () => { ed.pendingConnect = { insertEdgeId: conn.id }; openNodeLibraryDrawer(); }));
        g.appendChild(makeSvgButton(mx + 12, my, "×", () => deleteWire(conn.id)));
      }
      svg.appendChild(g);
    });
    if (ed.wireDraft) {
      const p = document.createElementNS("http://www.w3.org/2000/svg", "path");
      p.setAttribute("d", bezierPath(ed.wireDraft.x1, ed.wireDraft.y1, ed.wireDraft.x2, ed.wireDraft.y2));
      p.setAttribute("class", "wire-path preview");
      svg.appendChild(p);
    }
  }

  function makeSvgButton(cx, cy, label, onClick) {
    const g = document.createElementNS("http://www.w3.org/2000/svg", "g");
    g.setAttribute("class", "wire-ctrl-g"); g.addEventListener("click", (e) => { e.stopPropagation(); onClick(); });
    const r = document.createElementNS("http://www.w3.org/2000/svg", "rect");
    r.setAttribute("x", String(cx - 10)); r.setAttribute("y", String(cy - 10)); r.setAttribute("width", "20"); r.setAttribute("height", "20"); r.setAttribute("rx", "5"); r.setAttribute("class", "wire-ctrl-bg");
    const t = document.createElementNS("http://www.w3.org/2000/svg", "text");
    t.setAttribute("x", String(cx)); t.setAttribute("y", String(cy)); t.setAttribute("class", "wire-ctrl-text"); t.textContent = label;
    g.appendChild(r); g.appendChild(t); return g;
  }

  function addNodeToEditor(type) {
    const def = NODE_DEFS[type] || NODE_DEFS.log, ed = state.editor;
    pushUndo();
    let x = 220, y = 180;
    if (ed.pendingConnect?.from) { const src = ed.nodes.find((n) => n.id === ed.pendingConnect.from); if (src) { x = src.x + 290; y = src.y; } }
    else if (ed.pendingConnect?.insertEdgeId) { const edge = ed.connections.find((c) => c.id === ed.pendingConnect.insertEdgeId), a = ed.nodes.find((n) => n.id === edge?.from), b = ed.nodes.find((n) => n.id === edge?.to); if (a && b) { x = Math.round((a.x + b.x) / 2); y = Math.round((a.y + b.y) / 2); } }
    else if (ed.nodes.length) { const last = ed.nodes[ed.nodes.length - 1]; x = last.x + 280; y = last.y; }

    const newNode = { id: genId("node"), type, name: def.label, x: Math.round(x), y: Math.round(y), disabled: false, notes: "", credential_id: null, retry_on_fail: false, max_retries: 2, retry_delay_ms: 500, continue_on_fail: false, config: def.defaultConfig() };
    ed.nodes.push(newNode);
    if (ed.pendingConnect?.from && def.hasInput) ed.connections.push({ id: genId("edge"), from: ed.pendingConnect.from, from_port: ed.pendingConnect.from_port || "main", to: newNode.id });
    else if (ed.pendingConnect?.insertEdgeId && def.hasInput) {
      const idx = ed.connections.findIndex((c) => c.id === ed.pendingConnect.insertEdgeId);
      if (idx >= 0) { const old = ed.connections[idx]; ed.connections.splice(idx, 1, { id: genId("edge"), from: old.from, from_port: old.from_port, to: newNode.id }, { id: genId("edge"), from: newNode.id, from_port: getOutputsForNode(newNode)[0].id, to: old.to }); }
    }
    ed.pendingConnect = null; ed.selectedNodeId = newNode.id; closeNodeLibraryDrawer(); renderEditorAll();
  }

  function deleteNode(id) { pushUndo(); state.editor.nodes = state.editor.nodes.filter((n) => n.id !== id); state.editor.connections = state.editor.connections.filter((c) => c.from !== id && c.to !== id); if (state.editor.selectedNodeId === id) state.editor.selectedNodeId = null; if (state.editor.modalNodeId === id) closeNodeModal(); renderEditorAll(); }
  function deleteWire(id) { pushUndo(); state.editor.connections = state.editor.connections.filter((c) => c.id !== id); if (state.editor.selectedWireId === id) state.editor.selectedWireId = null; renderEditorAll(); }
  function duplicateNode(id) { const src = state.editor.nodes.find((n) => n.id === id); if (!src) return; pushUndo(); const c = structuredClone(src); c.id = genId("node"); c.name = `${src.name} (Copy)`; c.x += 40; c.y += 60; state.editor.nodes.push(c); state.editor.selectedNodeId = c.id; renderEditorAll(); }
  function toggleDisableNode(id) { const n = state.editor.nodes.find((x) => x.id === id); if (!n) return; pushUndo(); n.disabled = !n.disabled; renderEditorAll(); }

  function fitView() {
    const ed = state.editor;
    if (!ed.nodes.length) { ed.panX = 40; ed.panY = 40; ed.zoom = 1; updateCanvasTransform(); return; }
    const rect = $("canvasViewport").getBoundingClientRect(); if (!rect.width) return;
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    ed.nodes.forEach((n) => { minX = Math.min(minX, n.x); minY = Math.min(minY, n.y); maxX = Math.max(maxX, n.x + 224); maxY = Math.max(maxY, n.y + 100); });
    const w = Math.max(120, maxX - minX), h = Math.max(120, maxY - minY), pad = 70;
    ed.zoom = Math.max(0.45, Math.min(1.1, Math.min((rect.width - pad * 2) / w, (rect.height - pad * 2) / h)));
    ed.panX = (rect.width - w * ed.zoom) / 2 - minX * ed.zoom; ed.panY = (rect.height - h * ed.zoom) / 2 - minY * ed.zoom;
    updateCanvasTransform();
  }

  function tidyLayout() {
    const ed = state.editor; if (!ed.nodes.length) return; pushUndo();
    const incoming = new Set(ed.connections.map((c) => c.to));
    const roots = ed.nodes.filter((n) => !NODE_DEFS[n.type]?.hasInput || !incoming.has(n.id));
    const q = (roots.length ? roots : [ed.nodes[0]]).map((n) => ({ id: n.id, d: 0 })), depths = new Map();
    while (q.length) { const { id, d } = q.shift(); if (depths.has(id) && depths.get(id) >= d) continue; if (d > 25) continue; depths.set(id, d); ed.connections.filter((c) => c.from === id).forEach((c) => q.push({ id: c.to, d: d + 1 })); }
    const layers = new Map();
    ed.nodes.forEach((n) => { const d = depths.get(n.id) ?? 0; if (!layers.has(d)) layers.set(d, []); layers.get(d).push(n); });
    Array.from(layers.entries()).sort((a, b) => a[0] - b[0]).forEach(([d, grp]) => grp.forEach((n, i) => { n.x = 80 + d * 290; n.y = 80 + i * 145; }));
    renderEditorCanvas(); fitView();
  }

  function openNodeLibraryDrawer() {
    $("aiAssistDrawer").classList.add("hidden");
    const studio = document.querySelector(".editor-studio-grid");
    if (studio) studio.classList.remove("lib-collapsed");
    $("nodeLibraryDrawer").classList.remove("hidden");
    if (innerWidth <= 960) $("nodeLibraryDrawer").classList.add("mobile-open");
    renderNodeLibrary();
    $("nodeSearchInput").focus();
  }
  function closeNodeLibraryDrawer() {
    if (innerWidth <= 960) $("nodeLibraryDrawer").classList.remove("mobile-open");
    state.editor.pendingConnect = null;
  }
  function openAiDrawer() { $("aiAssistDrawer").classList.remove("hidden"); }

  function renderNodeLibrary() {
    const cats = ["All", "Trigger", "Flow", "Core", "Data", "Integrations", "AI"];
    if ($("nodeLibCount")) $("nodeLibCount").textContent = `${Object.keys(NODE_DEFS).length} nodes`;
    $("nodeLibraryCats").innerHTML = cats.map((c) => `<button class="cat-pill ${state.libCategory === c ? "active" : ""}" data-lib-cat="${c}" type="button">${c}</button>`).join("");
    $("nodeLibraryCats").querySelectorAll("[data-lib-cat]").forEach((b) => b.addEventListener("click", () => { state.libCategory = b.dataset.libCat; renderNodeLibrary(); }));
    const q = (state.libSearch || "").trim().toLowerCase(), feats = state.plan?.features || {};
    const items = Object.entries(NODE_DEFS).filter(([type, def]) => (state.libCategory === "All" || def.cat === state.libCategory) && (!q || def.label.toLowerCase().includes(q) || def.desc.toLowerCase().includes(q) || type.includes(q)));
    $("nodeLibraryList").innerHTML = items.map(([type, def]) => {
      const locked = def.reqFeature && !feats[def.reqFeature];
      return `<button class="lib-item" type="button" data-lib-add="${esc(type)}"><span class="node-glyph ${glyphClass(def.cat)}"><span class="material-symbols-outlined">${esc(def.icon || "extension")}</span></span><div><div class="lib-item-title">${esc(def.label)} ${locked ? `<span class="badge badge-pro">PRO</span>` : ""}</div><div class="lib-item-desc">${esc(def.desc)}</div></div></button>`;
    }).join("");
    $("nodeLibraryList").querySelectorAll("[data-lib-add]").forEach((b) => b.addEventListener("click", () => addNodeToEditor(b.dataset.libAdd)));
  }

  async function runAiAssist(action) {
    const box = $("aiAssistOutput");
    box.textContent = "Thinking...";
    try {
      const selNode = state.editor.nodes.find((n) => n.id === state.editor.selectedNodeId);
      const res = await api("/api/ai/assist", {
        method: "POST",
        body: JSON.stringify({
          action,
          prompt: $("aiNlPrompt").value || "",
          nodes: state.editor.nodes,
          connections: state.editor.connections,
          selected_node_type: selNode?.type || "webhook_trigger",
          error_message: state.editor.activeRun?.error || "",
        }),
      });

      if (action === "generate_workflow") {
        pushUndo();
        state.editor.name = res.name || state.editor.name;
        state.editor.nodes = res.nodes || [];
        state.editor.connections = res.connections || [];
        renderEditorAll();
        fitView();
        box.innerHTML = `<strong>Generated!</strong> ${esc(res.explanation || "")}`;
      } else if (action === "recommend_nodes") {
        box.innerHTML = (res.recommendations || []).map((r) => `<div style="margin-bottom:8px;"><button class="btn btn-sm" data-ai-rec="${esc(r.type)}" type="button">+ ${esc(r.type)}</button><div class="muted-sm">${esc(r.reason)}</div></div>`).join("");
        box.querySelectorAll("[data-ai-rec]").forEach((b) => b.addEventListener("click", () => addNodeToEditor(b.dataset.aiRec)));
      } else if (action === "optimize_workflow") {
        box.innerHTML = `<ul style="margin:0;padding-left:16px;">${(res.suggestions || []).map((s) => `<li>${esc(s)}</li>`).join("")}</ul>`;
      } else if (action === "explain_error") {
        box.innerHTML = `<div><strong>Likely Cause:</strong> ${esc(res.likely_cause)}</div><div style="margin-top:6px;"><strong>Recommended Fix:</strong> ${esc(res.recommended_fix)}</div>`;
      } else if (action === "generate_docs") {
        box.innerHTML = `<pre class="code-pre">${esc(res.markdown || "")}</pre>`;
      }
    } catch (err) { box.textContent = err.message; }
  }

  function showCanvasContextMenu(cx, cy) {
    const m = $("contextMenu");
    m.innerHTML = `<button class="ctx-item" data-cm="add"><span class="material-symbols-outlined">add_circle</span>Add Node</button><button class="ctx-item" data-cm="note"><span class="material-symbols-outlined">sticky_note_2</span>Add Sticky Note</button><button class="ctx-item" data-cm="ai"><span class="material-symbols-outlined">auto_awesome</span>AI Build</button><button class="ctx-item" data-cm="exec"><span class="material-symbols-outlined">play_arrow</span>Execute Workflow</button><div class="ctx-sep"></div><button class="ctx-item" data-cm="tidy"><span class="material-symbols-outlined">auto_fix_high</span>Tidy Layout</button><button class="ctx-item" data-cm="fit"><span class="material-symbols-outlined">fit_screen</span>Fit to View</button>`;
    m.classList.remove("hidden"); m.style.left = `${Math.min(cx, innerWidth - 200)}px`; m.style.top = `${Math.min(cy, innerHeight - 230)}px`;
    m.querySelectorAll("[data-cm]").forEach((b) => b.addEventListener("click", () => {
      hideContextMenu();
      const a = b.dataset.cm;
      if (a === "add") { state.editor.pendingConnect = null; openNodeLibraryDrawer(); }
      else if (a === "note") { addStickyNote(); }
      else if (a === "ai") openAiDrawer();
      else if (a === "exec") executeEditorWorkflow();
      else if (a === "tidy") tidyLayout();
      else if (a === "fit") fitView();
    }));
  }

  function addStickyNote() {
    const x = Math.round(140 - state.editor.panX / state.editor.zoom + Math.random() * 60);
    const y = Math.round(60 - state.editor.panY / state.editor.zoom + Math.random() * 40);
    state.editor.stickyNotes.push({ id: genId("note"), x, y, text: "Workflow note..." });
    markEditorDirty();
    renderStickyNotes();
  }

  function showNodeContextMenu(cx, cy, nodeId) {
    const n = state.editor.nodes.find((x) => x.id === nodeId); if (!n) return;
    const m = $("contextMenu");
    m.innerHTML = `<button class="ctx-item" data-ncm="open"><span class="material-symbols-outlined">edit</span>Open Editor</button><button class="ctx-item" data-ncm="dup"><span class="material-symbols-outlined">content_copy</span>Duplicate</button><button class="ctx-item" data-ncm="toggle"><span class="material-symbols-outlined">${n.disabled ? "play_arrow" : "pause"}</span>${n.disabled ? "Enable" : "Disable"}</button><button class="ctx-item" data-ncm="disc"><span class="material-symbols-outlined">link_off</span>Disconnect Wires</button><div class="ctx-sep"></div><button class="ctx-item danger" data-ncm="del"><span class="material-symbols-outlined">delete</span>Delete</button>`;
    m.classList.remove("hidden"); m.style.left = `${Math.min(cx, innerWidth - 200)}px`; m.style.top = `${Math.min(cy, innerHeight - 220)}px`;
    m.querySelectorAll("[data-ncm]").forEach((b) => b.addEventListener("click", () => {
      hideContextMenu();
      const a = b.dataset.ncm;
      if (a === "open") openNodeModal(nodeId);
      else if (a === "dup") duplicateNode(nodeId);
      else if (a === "toggle") toggleDisableNode(nodeId);
      else if (a === "disc") { pushUndo(); state.editor.connections = state.editor.connections.filter((c) => c.from !== nodeId && c.to !== nodeId); renderEditorAll(); }
      else if (a === "del") deleteNode(nodeId);
    }));
  }
  function hideContextMenu() { $("contextMenu").classList.add("hidden"); }

  async function saveEditorWorkflow() {
    const ed = state.editor, name = ($("editorNameInput").value || "").trim();
    if (!name) { toast("Workflow name cannot be empty", true); return null; }
    ed.name = name; ed.tags = ($("editorTagsInput").value || "").split(",").map((s) => s.trim()).filter(Boolean); ed.active = $("editorActiveToggle").checked;
    const payload = { name: ed.name, description: ed.description, tags: ed.tags, active: ed.active, nodes: ed.nodes, connections: ed.connections, sticky_notes: ed.stickyNotes || [], settings: ed.settings };
    try {
      const saved = ed.id ? await api(`/api/workflows/${ed.id}`, { method: "PUT", body: JSON.stringify(payload) }) : await api("/api/workflows", { method: "POST", body: JSON.stringify(payload) });
      ed.id = saved.id; ed.version = saved.version || ed.version; markEditorDirty(false); state.workflows = await api("/api/workflows"); renderEditorAll(); toast("Workflow saved"); return saved;
    } catch (err) { $("editorActiveToggle").checked = !ed.active; ed.active = !ed.active; toast(err.message, true); return null; }
  }

  async function executeEditorWorkflow() {
    let payload;
    try { payload = JSON.parse($("testPayloadInput").value || "{}"); } catch (err) { return toast("Invalid test JSON: " + err.message, true); }
    if (!state.editor.id || state.editor.dirty) { const saved = await saveEditorWorkflow(); if (!saved) return; }
    $("editorRunBtn").disabled = true; $("modalExecuteBtn").disabled = true; $("editorRunBtn").textContent = "Running...";
    try {
      const data = await api(`/api/workflows/${state.editor.id}/execute`, { method: "POST", body: JSON.stringify(payload) });
      state.editor.activeRun = data; state.editor.liveNodeStates.clear();
      renderEditorCanvas(); renderEditorBottomDrawer(); renderRightInspector();
      if (state.editor.modalNodeId) renderNodeModal();
      await loadEditorRunHistory();
      if (data.status === "success" && localStorage.getItem("rf_first_celebrated") !== "1") {
        localStorage.setItem("rf_first_celebrated", "1");
        fireConfetti();
        toast("First successful execution! Milestone unlocked.");
      } else {
        toast(data.status === "success" ? "Execution succeeded" : "Execution failed", data.status !== "success");
      }
    } catch (err) { toast(err.message, true); }
    finally { $("editorRunBtn").disabled = false; $("modalExecuteBtn").disabled = false; $("editorRunBtn").innerHTML = `<span class="material-symbols-outlined">play_arrow</span><span>Test Workflow</span>`; }
  }

  async function loadEditorRunHistory() {
    if (!state.editor.id) { state.editor.runHistory = []; renderEditorBottomDrawer(); return; }
    try { state.editor.runHistory = await api(`/api/workflows/${state.editor.id}/executions`); renderEditorBottomDrawer(); } catch { /* ignore */ }
  }

  function renderEditorBottomDrawer() {
    const r = state.editor.activeRun;
    $("editorRunStatusBadge").innerHTML = r ? `<span class="badge badge-${esc(r.status)}">${esc(r.status)} · ${r.duration_ms ?? 0}ms</span>` : "";
    $("editorFinalOutput").textContent = r ? JSON.stringify(r.output !== undefined ? r.output : r.final_output, null, 2) : "Click \"Test Workflow\" or POST to /webhook/<id>.";
    const steps = r?.steps || [];

    if ($("timelineSummary") && $("timelineChips") && $("timelineDot")) {
      $("timelineDot").style.background = r ? (r.status === "success" ? "var(--ok)" : r.status === "error" ? "var(--err)" : "var(--warn)") : "var(--outline)";
      $("timelineSummary").textContent = r ? `Last run ${r.status} in ${r.duration_ms ?? 0}ms` : "Ready — click Test Workflow or select a node to inspect";
      $("timelineChips").innerHTML = steps.slice(0, 5).map((s, idx) => `${idx > 0 ? `<span aria-hidden="true">&rarr;</span>` : ""}<span class="tl-chip ${s.status === "success" ? "ok" : ""}">${esc(s.node_name)} ${s.duration_ms ?? 0}ms</span>`).join("");
    }

    $("editorStepsTrace").innerHTML = steps.length
      ? steps.map((s) => `<div class="step-row"><div><strong>${esc(s.node_name)}</strong> <span class="muted-sm">(${esc(s.node_type)})</span> ${s.detail ? `— <span class="muted-sm">${esc(s.detail)}</span>` : ""}</div><div><span class="badge badge-${esc(s.status)}">${esc(s.status)}</span> <span class="muted-sm">${s.duration_ms}ms</span></div></div>`).join("")
      : `<div class="empty-state">No step trace yet.</div>`;
    $("editorConsoleLogs").textContent = r?.logs?.length ? r.logs.join("\n") : "No console logs yet.";
    const hist = state.editor.runHistory || [];
    $("editorRunHistory").innerHTML = hist.length
      ? `<table class="data-table"><thead><tr><th>Time</th><th>Trigger</th><th>Status</th><th>Duration</th><th>Action</th></tr></thead><tbody>${hist.map((ex) => `<tr><td class="muted-sm">${esc(ex.created_at)}</td><td><span class="badge badge-muted">${esc(ex.trigger_mode)}</span></td><td><span class="badge badge-${esc(ex.status)}">${esc(ex.status)}</span></td><td>${ex.duration_ms}ms</td><td style="display:flex;gap:6px;"><button class="btn btn-sm" data-replay-exec="${esc(ex.id)}" type="button">Inspect</button><button class="btn btn-sm" data-retry-exec="${esc(ex.id)}" type="button">Retry</button></td></tr>`).join("")}</tbody></table>`
      : `<div class="empty-state">No runs yet.</div>`;
    $("editorRunHistory").querySelectorAll("[data-replay-exec]").forEach((b) => b.addEventListener("click", () => { const ex = state.editor.runHistory.find((x) => x.id === b.dataset.replayExec); if (!ex) return; state.editor.activeRun = { status: ex.status, duration_ms: ex.duration_ms, ...(ex.output || {}) }; state.editor.liveNodeStates.clear(); renderEditorCanvas(); renderEditorBottomDrawer(); renderRightInspector(); toast("Loaded run onto canvas"); }));
    $("editorRunHistory").querySelectorAll("[data-retry-exec]").forEach((b) => b.addEventListener("click", async () => { try { const data = await api(`/api/executions/${b.dataset.retryExec}/retry`, { method: "POST" }); state.editor.activeRun = data; renderEditorCanvas(); renderRightInspector(); await loadEditorRunHistory(); toast("Retried"); } catch (err) { toast(err.message, true); } }));
  }

  // ---------------- SHARED NODE INSPECTOR + 3-PANE MODAL ----------------
  function openNodeModal(nodeId) { state.editor.modalNodeId = nodeId; state.editor.modalSubtab = "params"; renderNodeModal(); $("nodeModalBackdrop").classList.add("open"); }
  function closeNodeModal() { state.editor.modalNodeId = null; $("nodeModalBackdrop").classList.remove("open"); }
  function collectJsonPaths(obj, prefix = "", out = []) {
    if (!obj || typeof obj !== "object") return out;
    if (Array.isArray(obj)) { if (obj.length) collectJsonPaths(obj[0], prefix ? `${prefix}.0` : "0", out); return out; }
    Object.keys(obj).slice(0, 12).forEach((k) => { const p = prefix ? `${prefix}.${k}` : k; out.push(p); if (obj[k] && typeof obj[k] === "object" && out.length < 18) collectJsonPaths(obj[k], p, out); });
    return out;
  }

  function renderNodeConfigBody(body, node, subtab, pfx, onTitleChange, onSelfRedraw) {
    const def = NODE_DEFS[node.type] || NODE_DEFS.log;
    if (subtab === "settings") {
      body.innerHTML = `<div class="form-group"><label class="form-label">Disable Node</label><select id="${pfx}SetDisabled" class="input-ctrl full"><option value="false" ${!node.disabled ? "selected" : ""}>Enabled</option><option value="true" ${node.disabled ? "selected" : ""}>Disabled</option></select></div><div class="form-group"><label class="form-label">Retry On Fail</label><select id="${pfx}SetRetry" class="input-ctrl full"><option value="false" ${!node.retry_on_fail ? "selected" : ""}>Off</option><option value="true" ${node.retry_on_fail ? "selected" : ""}>On</option></select></div><div class="form-group"><label class="form-label">Max Retries</label><input id="${pfx}SetMaxRetries" class="input-ctrl full" type="number" min="1" max="5" value="${node.max_retries || 2}" /></div><div class="form-group"><label class="form-label">Wait (ms)</label><input id="${pfx}SetRetryDelay" class="input-ctrl full" type="number" min="100" max="5000" value="${node.retry_delay_ms || 500}" /></div><div class="form-group"><label class="form-label">On Error</label><select id="${pfx}SetContinue" class="input-ctrl full"><option value="false" ${!node.continue_on_fail ? "selected" : ""}>Stop</option><option value="true" ${node.continue_on_fail ? "selected" : ""}>Continue</option></select></div><div class="form-group"><label class="form-label">Notes</label><textarea id="${pfx}SetNotes" class="code-textarea">${esc(node.notes || "")}</textarea></div>`;
      $(`${pfx}SetDisabled`).addEventListener("change", (e) => { node.disabled = e.target.value === "true"; markEditorDirty(); renderEditorCanvas(); });
      $(`${pfx}SetRetry`).addEventListener("change", (e) => { node.retry_on_fail = e.target.value === "true"; markEditorDirty(); });
      $(`${pfx}SetMaxRetries`).addEventListener("input", (e) => { node.max_retries = Number(e.target.value) || 2; markEditorDirty(); });
      $(`${pfx}SetRetryDelay`).addEventListener("input", (e) => { node.retry_delay_ms = Number(e.target.value) || 500; markEditorDirty(); });
      $(`${pfx}SetContinue`).addEventListener("change", (e) => { node.continue_on_fail = e.target.value === "true"; markEditorDirty(); });
      $(`${pfx}SetNotes`).addEventListener("input", (e) => { node.notes = e.target.value; markEditorDirty(); });
      return;
    }

    const cfg = node.config || {};
    const credOptions = `<option value="">-- None --</option>` + state.credentials.map((c) => `<option value="${esc(c.id)}" ${node.credential_id === c.id ? "selected" : ""}>${esc(c.name)} (${esc(c.cred_type)})</option>`).join("");
    let html = `<div class="form-group"><label class="form-label">Node Name</label><input id="${pfx}NodeName" class="input-ctrl full" type="text" value="${esc(node.name || "")}" /></div>`;
    if (node.type === "webhook_trigger") html += `<div class="form-group"><label class="form-label">Webhook URL</label><input class="input-ctrl full" readonly value="${esc(state.editor.id ? `${location.origin}/webhook/${state.editor.id}` : "Save workflow first")}" /></div>`;
    else if (node.type === "schedule_trigger") html += `<div class="form-group"><label class="form-label">Interval (sec, min 15)</label><input id="${pfx}SchedSec" class="input-ctrl full" type="number" min="15" value="${Number(cfg.interval_seconds ?? 60)}" /></div>`;
    else if (node.type === "event_trigger" || node.type === "emit_event") html += `<div class="form-group"><label class="form-label">Event Name</label><input id="${pfx}EvtName" class="input-ctrl full" type="text" value="${esc(cfg.event_name || "")}" /></div>`;
    else if (node.type === "http_request") {
      const bodyStr = cfg.body == null ? "" : typeof cfg.body === "string" ? cfg.body : JSON.stringify(cfg.body, null, 2);
      html += `<div class="form-group"><label class="form-label">Credential</label><select id="${pfx}CredId" class="input-ctrl full">${credOptions}</select></div><div class="form-group"><label class="form-label">Method</label><select id="${pfx}HttpMethod" class="input-ctrl full">${["GET", "POST", "PUT", "PATCH", "DELETE"].map((m) => `<option value="${m}" ${(cfg.method || "GET") === m ? "selected" : ""}>${m}</option>`).join("")}</select></div><div class="form-group"><label class="form-label">URL</label><input id="${pfx}HttpUrl" class="input-ctrl full" type="text" value="${esc(cfg.url || "")}" /></div><div class="form-group"><label class="form-label">Headers (JSON)</label><textarea id="${pfx}HttpHeaders" class="code-textarea">${esc(JSON.stringify(cfg.headers || {}, null, 2))}</textarea></div><div class="form-group"><label class="form-label">Body</label><textarea id="${pfx}HttpBody" class="code-textarea">${esc(bodyStr)}</textarea></div>`;
    } else if (node.type === "set_json") html += `<div class="form-group"><label class="form-label">Mode</label><select id="${pfx}SetMode" class="input-ctrl full"><option value="merge" ${(cfg.mode || "merge") === "merge" ? "selected" : ""}>Merge</option><option value="replace" ${cfg.mode === "replace" ? "selected" : ""}>Replace</option></select></div><div class="form-group"><label class="form-label">Fields (JSON)</label><textarea id="${pfx}SetFields" class="code-textarea" style="min-height:150px;">${esc(JSON.stringify(cfg.fields || {}, null, 2))}</textarea></div>`;
    else if (node.type === "code_transform") html += `<div class="form-group"><label class="form-label">Operation</label><select id="${pfx}TransOp" class="input-ctrl full">${["pick", "omit", "template", "filter_array"].map((o) => `<option value="${o}" ${(cfg.operation || "pick") === o ? "selected" : ""}>${o}</option>`).join("")}</select></div><div class="form-group"><label class="form-label">Config JSON</label><textarea id="${pfx}TransCfg" class="code-textarea" style="min-height:150px;">${esc(JSON.stringify(cfg, null, 2))}</textarea></div>`;
    else if (node.type === "if_condition") {
      const op = cfg.operator || "equals", valStr = cfg.value == null ? "" : typeof cfg.value === "string" ? cfg.value : JSON.stringify(cfg.value);
      html += `<div class="form-group"><label class="form-label">Field Path</label><input id="${pfx}IfField" class="input-ctrl full" type="text" value="${esc(cfg.field || "")}" /></div><div class="form-group"><label class="form-label">Operator</label><select id="${pfx}IfOp" class="input-ctrl full">${["equals", "not_equals", "exists", "not_exists", "contains", "gt", "lt"].map((o) => `<option value="${o}" ${op === o ? "selected" : ""}>${o}</option>`).join("")}</select></div><div class="form-group"><label class="form-label">Expected Value</label><input id="${pfx}IfVal" class="input-ctrl full" type="text" value="${esc(valStr)}" /></div>`;
    } else if (node.type === "switch") {
      const cases = Array.isArray(cfg.cases) ? cfg.cases : [];
      html += `<div class="form-group"><label class="form-label">Field Path</label><input id="${pfx}SwField" class="input-ctrl full" type="text" value="${esc(cfg.field || "")}" /></div><div class="form-group"><label class="form-label"><span>Cases</span><button id="${pfx}SwAdd" class="btn btn-sm" type="button">+ Case</button></label>${cases.map((c, i) => `<div style="display:flex;gap:6px;margin-bottom:6px;"><input class="input-ctrl full" data-sw-case="${i}" value="${esc(c?.value ?? "")}" /><button class="btn btn-sm btn-danger" data-sw-del="${i}" type="button"><span class="material-symbols-outlined">delete</span></button></div>`).join("")}</div>`;
    } else if (node.type === "loop_items") html += `<div class="form-group"><label class="form-label">Array Path</label><input id="${pfx}LoopPath" class="input-ctrl full" type="text" value="${esc(cfg.items_path || "items")}" /></div><div class="form-group"><label class="form-label">Batch Size</label><input id="${pfx}LoopBatch" class="input-ctrl full" type="number" min="1" max="50" value="${Number(cfg.batch_size ?? 1)}" /></div>`;
    else if (node.type === "delay") html += `<div class="form-group"><label class="form-label">Delay (ms)</label><input id="${pfx}DelayMs" class="input-ctrl full" type="number" min="0" max="10000" value="${Number(cfg.ms ?? 500)}" /></div>`;
    else if (node.type === "data_table") html += `<div class="form-group"><label class="form-label">Table Name</label><input id="${pfx}TblName" class="input-ctrl full" type="text" value="${esc(cfg.table_name || "")}" /></div><div class="form-group"><label class="form-label">Operation</label><select id="${pfx}TblOp" class="input-ctrl full">${["insert", "list", "find", "delete"].map((o) => `<option value="${o}" ${(cfg.operation || "insert") === o ? "selected" : ""}>${o}</option>`).join("")}</select></div><div class="form-group"><label class="form-label">Config JSON</label><textarea id="${pfx}TblCfg" class="code-textarea">${esc(JSON.stringify(cfg, null, 2))}</textarea></div>`;
    else if (node.type === "ai_agent" || node.type === "llm_chat") {
      const tools = Array.isArray(cfg.tools) ? cfg.tools : [];
      html += `<div class="form-group"><label class="form-label">AI Credential</label><select id="${pfx}CredId" class="input-ctrl full">${credOptions}</select></div><div class="form-group"><label class="form-label">Provider</label><select id="${pfx}AiProv" class="input-ctrl full">${["openai", "anthropic", "gemini", "ollama"].map((p) => `<option value="${p}" ${(cfg.provider || "openai") === p ? "selected" : ""}>${p}</option>`).join("")}</select></div><div class="form-group"><label class="form-label">Model</label><input id="${pfx}AiModel" class="input-ctrl full" type="text" value="${esc(cfg.model || "gpt-4o-mini")}" /></div><div class="form-group"><label class="form-label">System Prompt</label><textarea id="${pfx}AiSys" class="code-textarea">${esc(cfg.system_prompt || "")}</textarea></div><div class="form-group"><label class="form-label">User Prompt</label><textarea id="${pfx}AiPrompt" class="code-textarea">${esc(cfg.prompt || "{{message}}")}</textarea></div>${node.type === "ai_agent" ? `<div class="form-group"><label class="form-label">Memory Session Key</label><input id="${pfx}AiSess" class="input-ctrl full" type="text" value="${esc(cfg.session_key || "")}" /></div><div class="form-group"><label class="form-label">Tools</label><div style="display:flex;flex-wrap:wrap;gap:8px;">${["calculator", "current_time", "http_fetch", "data_table_lookup", "data_table_insert"].map((t) => `<label style="font-size:12px;"><input type="checkbox" data-ai-tool="${t}" ${tools.includes(t) ? "checked" : ""} /> ${t}</label>`).join("")}</div></div>` : ""}`;
    } else if (node.type === "webhook_forward") html += `<div class="form-group"><label class="form-label">Credential</label><select id="${pfx}CredId" class="input-ctrl full">${credOptions}</select></div><div class="form-group"><label class="form-label">Target URL</label><input id="${pfx}FwdUrl" class="input-ctrl full" type="text" value="${esc(cfg.url || "")}" /></div>`;
    else if (node.type === "log") html += `<div class="form-group"><label class="form-label">Log Message</label><input id="${pfx}LogMsg" class="input-ctrl full" type="text" value="${esc(cfg.message || "")}" /></div>`;
    else html += `<div class="form-group"><label class="form-label">Credential (optional)</label><select id="${pfx}CredId" class="input-ctrl full">${credOptions}</select></div><div class="form-group"><label class="form-label">Node Configuration (JSON)</label><textarea id="${pfx}GenericCfg" class="code-textarea" style="min-height:175px;">${esc(JSON.stringify(cfg, null, 2))}</textarea></div>`;

    body.innerHTML = html;
    $(`${pfx}NodeName`).addEventListener("input", (e) => { node.name = e.target.value; onTitleChange(node.name || def.label); markEditorDirty(); renderEditorCanvas(); });
    if ($(`${pfx}CredId`)) $(`${pfx}CredId`).addEventListener("change", (e) => { node.credential_id = e.target.value || null; markEditorDirty(); });
    const bindJsonArea = (id, fn) => { const el = $(id); if (el) el.addEventListener("change", () => { try { fn(JSON.parse(el.value || "{}")); markEditorDirty(); renderEditorCanvas(); } catch (err) { toast("Invalid JSON: " + err.message, true); } }); };
    if ($(`${pfx}GenericCfg`)) bindJsonArea(`${pfx}GenericCfg`, (p) => { node.config = p; });
    if (node.type === "schedule_trigger") $(`${pfx}SchedSec`).addEventListener("input", (e) => { node.config.interval_seconds = Math.max(15, Number(e.target.value) || 60); markEditorDirty(); renderEditorCanvas(); });
    else if (node.type === "event_trigger" || node.type === "emit_event") $(`${pfx}EvtName`).addEventListener("input", (e) => { node.config.event_name = e.target.value; markEditorDirty(); renderEditorCanvas(); });
    else if (node.type === "http_request") { $(`${pfx}HttpMethod`).addEventListener("change", (e) => { node.config.method = e.target.value; markEditorDirty(); renderEditorCanvas(); }); $(`${pfx}HttpUrl`).addEventListener("input", (e) => { node.config.url = e.target.value; markEditorDirty(); renderEditorCanvas(); }); bindJsonArea(`${pfx}HttpHeaders`, (p) => { node.config.headers = p; }); $(`${pfx}HttpBody`).addEventListener("change", (e) => { const r = e.target.value.trim(); if (!r) node.config.body = null; else { try { node.config.body = JSON.parse(r); } catch { node.config.body = e.target.value; } } markEditorDirty(); }); }
    else if (node.type === "set_json") { $(`${pfx}SetMode`).addEventListener("change", (e) => { node.config.mode = e.target.value; markEditorDirty(); renderEditorCanvas(); }); bindJsonArea(`${pfx}SetFields`, (p) => { node.config.fields = p; }); }
    else if (node.type === "code_transform") { $(`${pfx}TransOp`).addEventListener("change", (e) => { node.config.operation = e.target.value; markEditorDirty(); renderEditorCanvas(); }); bindJsonArea(`${pfx}TransCfg`, (p) => { node.config = p; }); }
    else if (node.type === "if_condition") { $(`${pfx}IfField`).addEventListener("input", (e) => { node.config.field = e.target.value; markEditorDirty(); renderEditorCanvas(); }); $(`${pfx}IfOp`).addEventListener("change", (e) => { node.config.operator = e.target.value; markEditorDirty(); renderEditorCanvas(); }); $(`${pfx}IfVal`).addEventListener("input", (e) => { const r = e.target.value; node.config.value = r === "true" ? true : r === "false" ? false : (r !== "" && !Number.isNaN(Number(r)) ? Number(r) : r); markEditorDirty(); renderEditorCanvas(); }); }
    else if (node.type === "switch") { $(`${pfx}SwField`).addEventListener("input", (e) => { node.config.field = e.target.value; markEditorDirty(); renderEditorCanvas(); }); $(`${pfx}SwAdd`).addEventListener("click", () => { node.config.cases = Array.isArray(node.config.cases) ? node.config.cases : []; node.config.cases.push({ value: `case_${node.config.cases.length}` }); markEditorDirty(); renderEditorCanvas(); onSelfRedraw(); }); body.querySelectorAll("[data-sw-case]").forEach((i) => i.addEventListener("input", () => { node.config.cases[Number(i.dataset.swCase)] = { value: i.value }; markEditorDirty(); renderEditorCanvas(); })); body.querySelectorAll("[data-sw-del]").forEach((b) => b.addEventListener("click", () => { node.config.cases.splice(Number(b.dataset.swDel), 1); markEditorDirty(); renderEditorCanvas(); onSelfRedraw(); })); }
    else if (node.type === "loop_items") { $(`${pfx}LoopPath`).addEventListener("input", (e) => { node.config.items_path = e.target.value; markEditorDirty(); renderEditorCanvas(); }); $(`${pfx}LoopBatch`).addEventListener("input", (e) => { node.config.batch_size = Math.max(1, Number(e.target.value) || 1); markEditorDirty(); renderEditorCanvas(); }); }
    else if (node.type === "delay") $(`${pfx}DelayMs`).addEventListener("input", (e) => { node.config.ms = Math.min(10000, Math.max(0, Number(e.target.value) || 0)); markEditorDirty(); renderEditorCanvas(); });
    else if (node.type === "data_table") { $(`${pfx}TblName`).addEventListener("input", (e) => { node.config.table_name = e.target.value; markEditorDirty(); renderEditorCanvas(); }); $(`${pfx}TblOp`).addEventListener("change", (e) => { node.config.operation = e.target.value; markEditorDirty(); renderEditorCanvas(); }); bindJsonArea(`${pfx}TblCfg`, (p) => { node.config = p; }); }
    else if (node.type === "ai_agent" || node.type === "llm_chat") { $(`${pfx}AiProv`).addEventListener("change", (e) => { node.config.provider = e.target.value; markEditorDirty(); renderEditorCanvas(); }); $(`${pfx}AiModel`).addEventListener("input", (e) => { node.config.model = e.target.value; markEditorDirty(); renderEditorCanvas(); }); $(`${pfx}AiSys`).addEventListener("input", (e) => { node.config.system_prompt = e.target.value; markEditorDirty(); }); $(`${pfx}AiPrompt`).addEventListener("input", (e) => { node.config.prompt = e.target.value; markEditorDirty(); }); if ($(`${pfx}AiSess`)) $(`${pfx}AiSess`).addEventListener("input", (e) => { node.config.session_key = e.target.value; markEditorDirty(); }); body.querySelectorAll("[data-ai-tool]").forEach((c) => c.addEventListener("change", () => { node.config.tools = Array.from(body.querySelectorAll("[data-ai-tool]:checked")).map((x) => x.dataset.aiTool); markEditorDirty(); })); }
    else if (node.type === "webhook_forward") $(`${pfx}FwdUrl`).addEventListener("input", (e) => { node.config.url = e.target.value; markEditorDirty(); renderEditorCanvas(); });
    else if (node.type === "log") $(`${pfx}LogMsg`).addEventListener("input", (e) => { node.config.message = e.target.value; markEditorDirty(); renderEditorCanvas(); });
  }

  function renderRightInspector() {
    const titleEl = $("inspTitle"), bodyEl = $("inspBody");
    if (!titleEl || !bodyEl) return;
    document.querySelectorAll(".insp-tab").forEach((b) => b.classList.toggle("active", b.dataset.itab === state.editor.inspectorTab));
    const node = state.editor.nodes.find((n) => n.id === state.editor.selectedNodeId) || state.editor.nodes[0];
    if (!node) {
      titleEl.textContent = "Select a Node";
      bodyEl.innerHTML = `<div class="empty-state">Add a node from the left library to configure parameters and inspect JSON payloads.</div>`;
      return;
    }
    const def = NODE_DEFS[node.type] || NODE_DEFS.log;
    titleEl.textContent = node.name || def.label;
    if (state.editor.inspectorTab === "io") {
      const step = state.editor.activeRun?.steps?.find((s) => s.node_id === node.id);
      let sampleIn = {}; try { sampleIn = JSON.parse($("testPayloadInput").value || "{}"); } catch { sampleIn = {}; }
      const inputData = step ? step.input : sampleIn;
      const outData = step ? step.output : { note: "Run Test Workflow to inspect live output for this node." };
      bodyEl.innerHTML = `
        <div class="form-group"><div class="mini-label">Input Payload</div><pre class="code-pre">${esc(JSON.stringify(inputData ?? {}, null, 2))}</pre></div>
        <div class="form-group"><div class="mini-label" style="color:var(--cyan);">Output Payload ${step ? `(${esc(step.status)} · ${step.duration_ms}ms)` : ""}</div><pre class="code-pre">${esc(JSON.stringify(outData ?? {}, null, 2))}</pre></div>
      `;
      return;
    }
    renderNodeConfigBody(bodyEl, node, state.editor.inspectorTab, "ri", (t) => { titleEl.textContent = t; }, renderRightInspector);
  }

  function renderNodeModal() {
    const node = state.editor.nodes.find((n) => n.id === state.editor.modalNodeId); if (!node) return;
    const def = NODE_DEFS[node.type] || NODE_DEFS.log, step = state.editor.activeRun?.steps?.find((s) => s.node_id === node.id);
    $("modalGlyph").className = `node-glyph ${glyphClass(def.cat)}`; $("modalGlyph").innerHTML = `<span class="material-symbols-outlined">${esc(def.icon || "extension")}</span>`;
    $("modalTitle").textContent = node.name || def.label; $("modalTypeTag").textContent = node.type; $("modalNodeIdHint").textContent = node.id;
    document.querySelectorAll(".msubtab").forEach((b) => b.classList.toggle("active", b.dataset.mtab === state.editor.modalSubtab));

    let sampleIn = {}; try { sampleIn = JSON.parse($("testPayloadInput").value || "{}"); } catch { sampleIn = {}; }
    const inputData = step ? step.input : sampleIn;
    $("modalInputJson").textContent = JSON.stringify(inputData ?? {}, null, 2);
    $("modalInputChips").innerHTML = collectJsonPaths(inputData).map((p) => `<button class="expr-chip" type="button" data-copy-expr="{{${esc(p)}}}">{{${esc(p)}}}</button>`).concat([`<button class="expr-chip" type="button" data-copy-expr="{{$now}}">{{$now}}</button>`, `<button class="expr-chip" type="button" data-copy-expr="{{$uuid}}">{{$uuid}}</button>`]).join("");
    $("modalInputChips").querySelectorAll("[data-copy-expr]").forEach((c) => c.addEventListener("click", async () => { try { await navigator.clipboard.writeText(c.dataset.copyExpr); } catch { /* ignore */ } toast(`Copied ${c.dataset.copyExpr}`); }));

    if (step) { $("modalOutputStatus").innerHTML = `<span class="badge badge-${esc(step.status)}">${esc(step.status)} · ${step.duration_ms}ms</span>`; $("modalOutputDetail").textContent = step.detail || ""; $("modalOutputJson").textContent = JSON.stringify(step.output ?? {}, null, 2); }
    else { $("modalOutputStatus").innerHTML = ""; $("modalOutputDetail").textContent = "Not executed yet."; $("modalOutputJson").textContent = "Click 'Execute Workflow' to inspect output."; }

    renderNodeConfigBody($("modalParamsBody"), node, state.editor.modalSubtab, "m", (t) => { $("modalTitle").textContent = t; renderRightInspector(); }, renderNodeModal);
  }

  // ---------------- EXECUTIONS, CREDS, VARS, TABLES, TEMPLATES, SETTINGS ----------------
  async function loadGlobalExecutions() {
    const status = $("execStatusFilter").value;
    const [execs, wfs] = await Promise.all([api(`/api/executions?status=${encodeURIComponent(status)}`), api("/api/workflows")]);
    state.executions = execs; state.workflows = wfs;
    const wfMap = new Map(wfs.map((w) => [w.id, w.name]));
    $("globalExecTableWrap").innerHTML = execs.length
      ? `<table class="data-table"><thead><tr><th>Workflow</th><th>Trigger</th><th>Status</th><th>Duration</th><th>Time</th><th>Actions</th></tr></thead><tbody>${execs.map((ex) => `<tr class="${ex.id === state.selectedExecId ? "selected" : ""}" style="cursor:pointer" data-sel-exec="${esc(ex.id)}"><td><strong>${esc(wfMap.get(ex.workflow_id) || ex.workflow_id.slice(0, 8))}</strong></td><td><span class="badge badge-muted">${esc(ex.trigger_mode)}</span></td><td><span class="badge badge-${esc(ex.status)}">${esc(ex.status)}</span></td><td>${ex.duration_ms}ms</td><td class="muted-sm">${esc(ex.created_at)}</td><td style="display:flex;gap:5px;"><button class="btn btn-sm" data-g-retry="${esc(ex.id)}" type="button">Retry</button><button class="btn btn-sm" data-g-debug="${esc(ex.id)}" type="button">Debug</button></td></tr>`).join("")}</tbody></table>`
      : `<div class="empty-state">No executions found within your plan retention window.</div>`;
    $("globalExecTableWrap").querySelectorAll("[data-sel-exec]").forEach((tr) => tr.addEventListener("click", (e) => { if (!e.target.closest("button")) { state.selectedExecId = tr.dataset.selExec; loadGlobalExecutions(); } }));
    $("globalExecTableWrap").querySelectorAll("[data-g-retry]").forEach((b) => b.addEventListener("click", async () => { try { await api(`/api/executions/${b.dataset.gRetry}/retry`, { method: "POST" }); toast("Retried"); await loadGlobalExecutions(); } catch (err) { toast(err.message, true); } }));
    $("globalExecTableWrap").querySelectorAll("[data-g-debug]").forEach((b) => b.addEventListener("click", async () => { const ex = state.executions.find((x) => x.id === b.dataset.gDebug); if (!ex) return; await openWorkflowInEditor(ex.workflow_id); state.editor.activeRun = { status: ex.status, duration_ms: ex.duration_ms, ...(ex.output || {}) }; renderEditorCanvas(); renderEditorBottomDrawer(); }));

    const sel = execs.find((x) => x.id === state.selectedExecId) || execs[0];
    if (sel) {
      state.selectedExecId = sel.id; const out = sel.output || {}, steps = out.steps || [];
      $("globalExecDetail").innerHTML = `<div class="panel-card-head"><h3>Execution ${esc(sel.id.slice(0, 8))}</h3><span class="badge badge-${esc(sel.status)}">${esc(sel.status)} · ${sel.duration_ms}ms</span></div><div class="card-pad">${out.error ? `<p style="color:var(--err);font-weight:700;">${esc(out.error)}</p>` : ""}<div class="mini-label">Final Output</div><pre class="code-pre" style="margin-bottom:12px;">${esc(JSON.stringify(out.final_output ?? out, null, 2))}</pre><div class="mini-label">Steps (${steps.length})</div><div class="steps-trace-list">${steps.map((s) => `<div class="step-row"><span><strong>${esc(s.node_name)}</strong> (${esc(s.node_type)})</span><span class="badge badge-${esc(s.status)}">${esc(s.status)} · ${s.duration_ms}ms</span></div>`).join("")}</div></div>`;
    }
  }

  async function loadCredentialsView() {
    state.credentials = await api("/api/credentials");
    $("credentialsTableWrap").innerHTML = state.credentials.length
      ? `<table class="data-table"><thead><tr><th>Name</th><th>Type</th><th>Encryption</th><th>Masked Fields</th><th>Actions</th></tr></thead><tbody>${state.credentials.map((c) => `<tr><td><strong>${esc(c.name)}</strong></td><td><span class="badge badge-muted">${esc(c.cred_type)}</span></td><td><span class="badge ${c.is_zk ? "badge-ok" : "badge-pro"}">${c.is_zk ? "ZK E2E" : "AES-256-GCM"}</span></td><td class="muted-sm"><code>${esc(JSON.stringify(c.fields_masked))}</code></td><td style="display:flex;gap:6px;"><button class="btn btn-sm" data-test-cred="${esc(c.id)}" type="button"><span class="material-symbols-outlined">bolt</span>Test</button><button class="btn btn-sm btn-danger" data-del-cred="${esc(c.id)}" type="button"><span class="material-symbols-outlined">delete</span></button></td></tr>`).join("")}</tbody></table>`
      : `<div class="empty-state"><span class="material-symbols-outlined empty-ico">key</span><div>No encrypted credentials configured yet.</div></div>`;
    $("credentialsTableWrap").querySelectorAll("[data-test-cred]").forEach((b) => b.addEventListener("click", async () => {
      try { const res = await api(`/api/credentials/${b.dataset.testCred}/test`, { method: "POST" }); toast(res.message || "Credential verified"); }
      catch (err) { toast(err.message, true); }
    }));
    $("credentialsTableWrap").querySelectorAll("[data-del-cred]").forEach((b) => b.addEventListener("click", async () => { if (!confirm("Delete credential?")) return; try { await api(`/api/credentials/${b.dataset.delCred}`, { method: "DELETE" }); toast("Deleted"); await loadCredentialsView(); } catch (err) { toast(err.message, true); } }));
  }

  async function loadIntegrationsView() {
    if (!state.integrations.length) state.integrations = await api("/api/integrations");
    const cats = ["All", ...new Set(state.integrations.map((i) => i.category))];
    const catSel = $("integCatSelect");
    if (!catSel.options.length) catSel.innerHTML = cats.map((c) => `<option value="${esc(c)}">${esc(c)}</option>`).join("");
    renderIntegrationsGrid();
  }

  function renderIntegrationsGrid() {
    const q = ($("integSearchInput").value || "").trim().toLowerCase();
    const cat = $("integCatSelect").value || "All";
    const items = state.integrations.filter((i) => (cat === "All" || i.category === cat) && (!q || i.name.toLowerCase().includes(q) || i.category.toLowerCase().includes(q) || (i.operations || []).some((o) => o.label.toLowerCase().includes(q))));
    $("integrationsGrid").innerHTML = items.length
      ? items.map((it) => `
        <article class="integ-card">
          <div>
            <div class="integ-card-head">
              <div class="integ-title-row">
                <div class="integ-icon-box"><span class="material-symbols-outlined">${esc(it.icon || "extension")}</span></div>
                <div>
                  <strong>${esc(it.name)}</strong>
                  <div class="muted-sm" style="font-size:11.5px;">${esc(it.category)}</div>
                </div>
              </div>
              <span class="badge ${it.compatibility_status === "configurable_rest" ? "badge-ok" : "badge-warn"}">${it.compatibility_status === "configurable_rest" ? "REST" : "OAuth2"}</span>
            </div>
            <div class="integ-ops" style="margin-top:12px;">
              ${(it.operations || []).slice(0, 4).map((op) => `<span class="op-chip" title="${esc(op.description)}">${esc(op.method)} ${esc(op.label)}</span>`).join("")}
            </div>
          </div>
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;padding-top:10px;border-top:1px solid var(--border);">
            <span class="muted-sm" style="font-size:11px;">${esc((it.auth_methods || []).join(" · "))}</span>
            <button class="btn btn-sm btn-primary" data-use-integ="${esc(it.id)}" type="button"><span class="material-symbols-outlined">add</span><span>Use in Studio</span></button>
          </div>
        </article>
      `).join("")
      : `<div class="empty-state"><span class="material-symbols-outlined empty-ico">extension_off</span><div>No matching integrations found.</div></div>`;

    $("integrationsGrid").querySelectorAll("[data-use-integ]").forEach((b) => b.addEventListener("click", () => {
      const it = state.integrations.find((x) => x.id === b.dataset.useInteg);
      if (!it) return;
      startNewWorkflowInEditor();
      state.editor.name = `${it.name} Automation`;
      const firstOp = (it.operations || [])[0];
      state.editor.nodes.push({
        id: genId("node"),
        type: "integration_action",
        name: `${it.name}: ${firstOp?.label || "Action"}`,
        x: 720, y: 180, disabled: false, notes: "",
        config: { integration_id: it.id, operation_id: firstOp?.id || "action", params: {}, body: {} },
      });
      state.editor.connections.push({ id: genId("edge"), from: state.editor.nodes[1].id, from_port: "main", to: state.editor.nodes[2].id });
      renderEditorAll();
      fitView();
      toast(`Added ${it.name} node in Studio`);
    }));
  }

  async function loadApprovalsView() {
    state.approvals = await api("/api/approvals");
    updateApprovalsBadge();
    const list = state.approvals || [];
    $("approvalsWrap").innerHTML = list.length
      ? `<table class="data-table"><thead><tr><th>Title</th><th>Message</th><th>Status</th><th>Decided By</th><th>Created</th><th>Action</th></tr></thead><tbody>${list.map((a) => `
        <tr>
          <td><strong>${esc(a.title)}</strong></td>
          <td class="muted-sm">${esc(a.message)}</td>
          <td><span class="badge ${a.status === "approved" ? "badge-ok" : a.status === "rejected" ? "badge-error" : "badge-warn"}">${esc(a.status)}</span></td>
          <td class="muted-sm">${esc(a.decided_by || "—")}</td>
          <td class="muted-sm">${esc(a.created_at)}</td>
          <td style="display:flex;gap:6px;">
            ${a.status === "pending"
              ? `<button class="btn btn-sm btn-primary" data-aprv-ok="${esc(a.execution_id)}" type="button"><span class="material-symbols-outlined">check</span>Approve</button><button class="btn btn-sm btn-danger" data-aprv-no="${esc(a.execution_id)}" type="button"><span class="material-symbols-outlined">close</span>Reject</button>`
              : `<span class="muted-sm">Finalized</span>`}
          </td>
        </tr>`).join("")}</tbody></table>`
      : `<div class="empty-state"><span class="material-symbols-outlined empty-ico">verified_user</span><div>No pending or historical human approval checkpoints.</div></div>`;

    $("approvalsWrap").querySelectorAll("[data-aprv-ok]").forEach((b) => b.addEventListener("click", async () => {
      try { await api(`/api/executions/${b.dataset.aprvOk}/approve`, { method: "POST", body: JSON.stringify({ approved: true }) }); toast("Approved & resumed workflow"); await loadApprovalsView(); }
      catch (err) { toast(err.message, true); }
    }));
    $("approvalsWrap").querySelectorAll("[data-aprv-no]").forEach((b) => b.addEventListener("click", async () => {
      try { await api(`/api/executions/${b.dataset.aprvNo}/approve`, { method: "POST", body: JSON.stringify({ approved: false }) }); toast("Rejected execution"); await loadApprovalsView(); }
      catch (err) { toast(err.message, true); }
    }));
  }

  async function openVersionsDialog() {
    if (!state.editor.id) return toast("Save the workflow first to view version snapshots", true);
    try {
      const vers = await api(`/api/workflows/${state.editor.id}/versions`);
      openDialog(`Version History: ${state.editor.name}`, vers.length
        ? `<table class="data-table"><thead><tr><th>Ver</th><th>Author</th><th>Saved</th><th>Action</th></tr></thead><tbody>${vers.map((v) => `<tr><td><span class="badge badge-pro">v${v.version}</span></td><td class="muted-sm">${esc(v.created_by_email)}</td><td class="muted-sm">${esc(v.created_at)}</td><td><button class="btn btn-sm btn-primary" data-rb-ver="${v.version}" type="button"><span class="material-symbols-outlined">restore</span>Rollback</button></td></tr>`).join("")}</tbody></table>`
        : `<div class="empty-state">No previous versions recorded yet.</div>`);
      $("dialogBody").querySelectorAll("[data-rb-ver]").forEach((b) => b.addEventListener("click", async () => {
        try {
          const updated = await api(`/api/workflows/${state.editor.id}/versions/${b.dataset.rbVer}/rollback`, { method: "POST" });
          state.workflows = await api("/api/workflows");
          closeDialog();
          await openWorkflowInEditor(updated.id);
          toast(`Rolled back to snapshot v${b.dataset.rbVer}`);
        } catch (err) { toast(err.message, true); }
      }));
    } catch (err) { toast(err.message, true); }
  }

  function openNewCredentialDialog() {
    openDialog("Add Encrypted Credential", `
      <div class="form-group"><label class="form-label">Name</label><input id="dlgCredName" class="input-ctrl full" placeholder="OpenAI Key" /></div>
      <div class="form-group"><label class="form-label">Type</label><select id="dlgCredType" class="input-ctrl full">${Object.keys(CRED_SCHEMAS).map((t) => `<option value="${t}">${t}</option>`).join("")}</select></div>
      <div id="dlgCredFields"></div>
      <div class="form-group"><label><input id="dlgCredZk" type="checkbox" /> Encrypt Zero-Knowledge E2E on device (Server/Admin cannot decrypt; for browser vault storage)</label></div>
      <button id="dlgCredSave" class="btn btn-primary btn-block" type="button">Save Credential</button>
    `);
    const renderFields = () => { $("dlgCredFields").innerHTML = (CRED_SCHEMAS[$("dlgCredType").value] || []).map((f) => `<div class="form-group"><label class="form-label">${esc(f.label)}</label><input class="input-ctrl full" data-cred-field="${esc(f.key)}" type="${f.secret ? "password" : "text"}" placeholder="${esc(f.placeholder || "")}" /></div>`).join(""); };
    $("dlgCredType").addEventListener("change", renderFields); renderFields();
    $("dlgCredSave").addEventListener("click", async () => {
      let data = {};
      $("dlgCredFields").querySelectorAll("[data-cred-field]").forEach((i) => { if (i.value) data[i.dataset.credField] = i.value; });
      const isZk = $("dlgCredZk").checked;
      try {
        if (isZk) {
          if (!state.unlockedWdek) return toast("Generate or unlock your Zero-Knowledge keypair in Security first", true);
          data = await window.RustFlowZK.encryptJson(state.unlockedWdek, data);
        }
        await api("/api/credentials", { method: "POST", body: JSON.stringify({ name: $("dlgCredName").value, cred_type: $("dlgCredType").value, is_zk: isZk, data }) });
        closeDialog(); toast("Credential saved"); await loadCredentialsView();
      } catch (err) { toast(err.message, true); }
    });
  }

  async function loadVariablesView() {
    state.variables = await api("/api/variables");
    $("variablesTableWrap").innerHTML = state.variables.length
      ? `<table class="data-table"><thead><tr><th>Key</th><th>Expression</th><th>Value</th><th>Secret</th><th>Actions</th></tr></thead><tbody>${state.variables.map((v) => `<tr><td><strong>${esc(v.key)}</strong></td><td><code>{{$vars.${esc(v.key)}}}</code></td><td><code>${esc(v.value)}</code></td><td>${v.is_secret ? "Yes" : "No"}</td><td><button class="btn btn-sm btn-danger" data-del-var="${esc(v.id)}" type="button">Delete</button></td></tr>`).join("")}</tbody></table>`
      : `<div class="empty-state">No variables defined.</div>`;
    $("variablesTableWrap").querySelectorAll("[data-del-var]").forEach((b) => b.addEventListener("click", async () => { try { await api(`/api/variables/${b.dataset.delVar}`, { method: "DELETE" }); toast("Deleted"); await loadVariablesView(); } catch (err) { toast(err.message, true); } }));
  }

  function openNewVariableDialog() {
    openDialog("Upsert Variable", `<div class="form-group"><label class="form-label">Key</label><input id="dlgVarKey" class="input-ctrl full" placeholder="API_HOST" /></div><div class="form-group"><label class="form-label">Value</label><input id="dlgVarVal" class="input-ctrl full" /></div><div class="form-group"><label><input id="dlgVarSecret" type="checkbox" /> Mask as secret (redacted in execution logs)</label></div><button id="dlgVarSave" class="btn btn-primary btn-block" type="button">Save Variable</button>`);
    $("dlgVarSave").addEventListener("click", async () => { try { await api("/api/variables", { method: "POST", body: JSON.stringify({ key: $("dlgVarKey").value, value: $("dlgVarVal").value, is_secret: $("dlgVarSecret").checked }) }); closeDialog(); toast("Saved"); await loadVariablesView(); } catch (err) { toast(err.message, true); } });
  }

  async function loadTablesView() {
    state.tables = await api("/api/tables");
    $("tablesListWrap").innerHTML = state.tables.length ? `<table class="data-table"><thead><tr><th>Name</th><th>Columns</th><th>Actions</th></tr></thead><tbody>${state.tables.map((t) => `<tr class="${t.id === state.selectedTableId ? "selected" : ""}" style="cursor:pointer" data-sel-tbl="${esc(t.id)}"><td><strong>${esc(t.name)}</strong></td><td class="muted-sm">${esc(JSON.stringify(t.columns))}</td><td><button class="btn btn-sm btn-danger" data-del-tbl="${esc(t.id)}" type="button">Delete</button></td></tr>`).join("")}</tbody></table>` : `<div class="empty-state">No Data Tables yet.</div>`;
    $("tablesListWrap").querySelectorAll("[data-sel-tbl]").forEach((tr) => tr.addEventListener("click", (e) => { if (!e.target.closest("button")) { state.selectedTableId = tr.dataset.selTbl; loadTablesView(); } }));
    $("tablesListWrap").querySelectorAll("[data-del-tbl]").forEach((b) => b.addEventListener("click", async () => { if (!confirm("Delete table?")) return; try { await api(`/api/tables/${b.dataset.delTbl}`, { method: "DELETE" }); state.selectedTableId = null; await loadTablesView(); } catch (err) { toast(err.message, true); } }));
    const activeTbl = state.tables.find((t) => t.id === state.selectedTableId) || state.tables[0];
    if (activeTbl) {
      state.selectedTableId = activeTbl.id;
      const rows = await api(`/api/tables/${activeTbl.id}/rows`);
      $("tableRowsWrap").innerHTML = `<div class="panel-card-head"><h3>Rows: ${esc(activeTbl.name)}</h3><button id="insertRowBtn" class="btn btn-sm btn-primary" type="button"><span class="material-symbols-outlined">add</span>Insert Row</button></div>${rows.length ? `<table class="data-table"><thead><tr><th>Data JSON</th><th>Created</th><th>Action</th></tr></thead><tbody>${rows.map((r) => `<tr><td><code>${esc(JSON.stringify(r.data))}</code></td><td class="muted-sm">${esc(r.created_at)}</td><td><button class="btn btn-sm btn-danger" data-del-row="${esc(r.id)}" type="button"><span class="material-symbols-outlined">delete</span></button></td></tr>`).join("")}</tbody></table>` : `<div class="empty-state"><span class="material-symbols-outlined empty-ico">table_rows</span><div>No rows yet.</div></div>`}`;
      $("insertRowBtn").addEventListener("click", () => {
        openDialog(`Insert Row into ${activeTbl.name}`, `<div class="form-group"><label class="form-label">Row JSON</label><textarea id="dlgRowJson" class="code-textarea">{"name":"Ada","status":"active"}</textarea></div><button id="dlgRowSave" class="btn btn-primary btn-block" type="button">Insert</button>`);
        $("dlgRowSave").addEventListener("click", async () => { try { await api(`/api/tables/${activeTbl.id}/rows`, { method: "POST", body: JSON.stringify({ data: JSON.parse($("dlgRowJson").value) }) }); closeDialog(); toast("Inserted"); await loadTablesView(); } catch (err) { toast(err.message, true); } });
      });
      $("tableRowsWrap").querySelectorAll("[data-del-row]").forEach((b) => b.addEventListener("click", async () => { try { await api(`/api/tables/${activeTbl.id}/rows/${b.dataset.delRow}`, { method: "DELETE" }); await loadTablesView(); } catch (err) { toast(err.message, true); } }));
    } else { $("tableRowsWrap").innerHTML = `<div class="empty-state">Create or select a Data Table.</div>`; }
  }

  function openNewTableDialog() {
    openDialog("Create Data Table", `<div class="form-group"><label class="form-label">Table Name</label><input id="dlgTblName" class="input-ctrl full" placeholder="events" /></div><div class="form-group"><label class="form-label">Columns</label><input id="dlgTblCols" class="input-ctrl full" value="name, status, notes" /></div><button id="dlgTblSave" class="btn btn-primary btn-block" type="button">Create Table</button>`);
    $("dlgTblSave").addEventListener("click", async () => { try { const tbl = await api("/api/tables", { method: "POST", body: JSON.stringify({ name: $("dlgTblName").value, columns: $("dlgTblCols").value.split(",").map((s) => s.trim()).filter(Boolean) }) }); state.selectedTableId = tbl.id; closeDialog(); toast("Created"); await loadTablesView(); } catch (err) { toast(err.message, true); } });
  }

  async function loadTemplatesView() {
    state.templates = await api("/api/templates");
    const cats = ["All", ...new Set(state.templates.map((t) => t.category))];
    const sel = $("tplCatSelect");
    if (sel && !sel.options.length) sel.innerHTML = cats.map((c) => `<option value="${esc(c)}">${esc(c)}</option>`).join("");
    renderTemplatesGrid();
  }

  function renderTemplatesGrid() {
    const q = ($("tplSearchInput")?.value || "").trim().toLowerCase();
    const cat = $("tplCatSelect")?.value || "All";
    const items = state.templates.filter((t) => (cat === "All" || t.category === cat) && (!q || t.name.toLowerCase().includes(q) || t.description.toLowerCase().includes(q) || (t.tags || []).some((x) => x.toLowerCase().includes(q))));
    $("templatesGrid").innerHTML = items.length
      ? items.map((t) => `
        <div class="template-card">
          <div>
            <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;margin-bottom:6px;">
              <span class="pill pill-violet">${esc(t.category)}</span>
              <span class="badge ${t.is_premium ? "pill-amber" : "badge-muted"}">${esc(t.difficulty || "Starter")}${t.is_premium ? " · PRO" : ""}</span>
            </div>
            <h3>${esc(t.name)}</h3>
            <p>${esc(t.description)}</p>
          </div>
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;padding-top:10px;border-top:1px solid var(--border);">
            <div style="display:flex;gap:4px;flex-wrap:wrap;">${(t.required_integrations || t.tags || []).slice(0, 3).map((tg) => `<span class="badge badge-muted">${esc(tg)}</span>`).join("")}</div>
            <button class="btn btn-sm btn-primary" data-use-tpl="${esc(t.id)}" type="button"><span class="material-symbols-outlined">content_copy</span>Use Template</button>
          </div>
        </div>`).join("")
      : `<div class="empty-state"><span class="material-symbols-outlined empty-ico">apps</span><div>No matching workflow templates.</div></div>`;
    $("templatesGrid").querySelectorAll("[data-use-tpl]").forEach((b) => b.addEventListener("click", async () => { try { const created = await api(`/api/templates/${b.dataset.useTpl}/use`, { method: "POST" }); state.workflows = await api("/api/workflows"); toast("Template cloned"); await openWorkflowInEditor(created.id); } catch (err) { toast(err.message, true); } }));
  }

  async function loadSettingsView() {
    const ws = state.workspaces.find((w) => w.id === state.workspaceId);
    $("wsSettingsName").value = ws?.name || ""; $("wsSettingsJson").value = JSON.stringify(ws?.settings || {}, null, 2);
    state.users = await api("/api/users");
    $("usersTableWrap").innerHTML = `<table class="data-table"><thead><tr><th>Name</th><th>Email</th><th>Role</th><th>Joined</th><th>Action</th></tr></thead><tbody>${state.users.map((u) => `<tr><td><strong>${esc(u.name)}</strong></td><td>${esc(u.email)}</td><td><select class="input-ctrl" style="height:28px;" data-user-role="${esc(u.id)}">${["owner", "admin", "editor", "viewer"].map((r) => `<option value="${r}" ${u.role === r ? "selected" : ""}>${r}</option>`).join("")}</select></td><td class="muted-sm">${esc(u.created_at)}</td><td><button class="btn btn-sm btn-danger" data-del-user="${esc(u.id)}" type="button" ${u.id === state.user?.id ? "disabled" : ""}>Remove</button></td></tr>`).join("")}</tbody></table>`;
    $("usersTableWrap").querySelectorAll("[data-user-role]").forEach((sel) => sel.addEventListener("change", async () => { try { await api(`/api/users/${sel.dataset.userRole}/role`, { method: "PUT", body: JSON.stringify({ role: sel.value }) }); toast("Updated role"); await bootstrapSession(); } catch (err) { toast(err.message, true); await loadSettingsView(); } }));
    $("usersTableWrap").querySelectorAll("[data-del-user]").forEach((b) => b.addEventListener("click", async () => { if (!confirm("Remove member?")) return; try { await api(`/api/users/${b.dataset.delUser}`, { method: "DELETE" }); toast("Removed"); await loadSettingsView(); } catch (err) { toast(err.message, true); } }));
  }

  function openDialog(title, html) { $("dialogTitle").textContent = title; $("dialogBody").innerHTML = html; $("dialogBackdrop").classList.add("open"); }
  function closeDialog() { $("dialogBackdrop").classList.remove("open"); }

  // ---------------- EVENT WIRING ----------------
  document.querySelectorAll(".nav-item").forEach((b) => b.addEventListener("click", () => switchView(b.dataset.view)));
  document.querySelectorAll("[data-goto]").forEach((b) => b.addEventListener("click", () => switchView(b.dataset.goto)));
  document.querySelectorAll("[data-pub-cycle]").forEach((b) => b.addEventListener("click", () => { document.querySelectorAll("[data-pub-cycle]").forEach((x) => x.classList.remove("active")); b.classList.add("active"); state.billingCycle = b.dataset.pubCycle; renderPublicPricing(); }));
  document.querySelectorAll("[data-ws-cycle]").forEach((b) => b.addEventListener("click", () => { document.querySelectorAll("[data-ws-cycle]").forEach((x) => x.classList.remove("active")); b.classList.add("active"); state.billingCycle = b.dataset.wsCycle; loadBillingView(); }));

  $("themeToggleBtn").addEventListener("click", toggleTheme);
  $("landingThemeBtn").addEventListener("click", toggleTheme);
  if ($("topbarThemeBtn")) $("topbarThemeBtn").addEventListener("click", toggleTheme);
  if ($("topbarSearchInput")) $("topbarSearchInput").addEventListener("click", openCommandPalette);
  if ($("topbarAiQuickBtn")) $("topbarAiQuickBtn").addEventListener("click", async () => { startNewWorkflowInEditor(); openAiDrawer(); });

  $("landingLoginBtn").addEventListener("click", () => openAuthModal("login"));
  $("landingSignupBtn").addEventListener("click", () => openAuthModal("register"));
  $("heroStartFreeBtn").addEventListener("click", () => openAuthModal("register"));
  if ($("landingOpenEditorBtn")) $("landingOpenEditorBtn").addEventListener("click", () => openAuthModal("register"));
  if ($("landingBrowseTplBtn")) $("landingBrowseTplBtn").addEventListener("click", () => openAuthModal("register"));
  document.querySelectorAll(".landing-try-btn").forEach((b) => b.addEventListener("click", () => openAuthModal("register")));
  $("authCloseBtn").addEventListener("click", closeAuthModal);

  if ($("dashAiForm")) {
    $("dashAiForm").addEventListener("submit", async (e) => {
      e.preventDefault();
      const prompt = ($("dashAiPrompt").value || "").trim();
      if (!prompt) return toast("Describe the workflow you want AI to build", true);
      $("dashAiSubmitBtn").disabled = true;
      try {
        const res = await api("/api/ai/assist", { method: "POST", body: JSON.stringify({ action: "generate_workflow", prompt }) });
        startNewWorkflowInEditor();
        state.editor.name = res.name || "AI Generated Flow";
        state.editor.nodes = res.nodes || [];
        state.editor.connections = res.connections || [];
        markEditorDirty();
        renderEditorAll();
        fitView();
        $("dashAiPrompt").value = "";
        toast("Generated AI workflow draft in Studio");
      } catch (err) { toast(err.message, true); }
      finally { $("dashAiSubmitBtn").disabled = false; }
    });
  }

  document.querySelectorAll(".insp-tab").forEach((b) => b.addEventListener("click", () => { state.editor.inspectorTab = b.dataset.itab; renderRightInspector(); }));
  if ($("inspExpandModalBtn")) $("inspExpandModalBtn").addEventListener("click", () => { const nid = state.editor.selectedNodeId || state.editor.nodes[0]?.id; if (nid) openNodeModal(nid); });

  $("sidebarUpgradeBtn").addEventListener("click", () => switchView("billing"));
  $("dashUpgradeBtn").addEventListener("click", () => switchView("billing"));
  $("dashAiBuildBtn").addEventListener("click", async () => { startNewWorkflowInEditor(); openAiDrawer(); });
  $("adminRefreshBtn").addEventListener("click", loadAdminView);
  $("adminNewPlanBtn").addEventListener("click", () => openAdminPlanModal(null));

  $("cmdPaletteTriggerBtn").addEventListener("click", openCommandPalette);
  $("cmdPaletteBackdrop").addEventListener("click", (e) => { if (e.target === $("cmdPaletteBackdrop")) closeCommandPalette(); });
  $("cmdPaletteInput").addEventListener("input", (e) => renderCommandPalette(e.target.value));

  $("secRefreshBtn").addEventListener("click", loadSecurityView);
  if ($("secExportDataBtn")) {
    $("secExportDataBtn").addEventListener("click", async () => {
      try {
        const dump = await api("/api/security/export");
        const a = document.createElement("a");
        a.href = URL.createObjectURL(new Blob([JSON.stringify(dump, null, 2)], { type: "application/json" }));
        a.download = `rustflow-workspace-export-${new Date().toISOString().slice(0, 10)}.json`;
        a.click();
        toast("Workspace export downloaded");
      } catch (err) { toast(err.message, true); }
    });
  }
  if ($("integSearchInput")) $("integSearchInput").addEventListener("input", renderIntegrationsGrid);
  if ($("integCatSelect")) $("integCatSelect").addEventListener("change", renderIntegrationsGrid);
  if ($("tplSearchInput")) $("tplSearchInput").addEventListener("input", renderTemplatesGrid);
  if ($("tplCatSelect")) $("tplCatSelect").addEventListener("change", renderTemplatesGrid);
  if ($("submitTemplateBtn")) {
    $("submitTemplateBtn").addEventListener("click", () => {
      openDialog("Publish Community Template", `
        <div class="form-group"><label class="form-label">Template Name</label><input id="ctName" class="input-ctrl full" placeholder="Slack Alert Pipeline" /></div>
        <div class="form-group"><label class="form-label">Category</label><input id="ctCat" class="input-ctrl full" value="AI Agents" /></div>
        <div class="form-group"><label class="form-label">Description</label><textarea id="ctDesc" class="code-textarea" placeholder="Describe what this workflow automates..."></textarea></div>
        <div class="form-group"><label class="form-label">Source Workflow</label><select id="ctSrcWf" class="input-ctrl full">${state.workflows.map((w) => `<option value="${esc(w.id)}">${esc(w.name)}</option>`).join("")}</select></div>
        <button id="ctPublishBtn" class="btn btn-primary btn-block" type="button">Publish to Workspace Templates</button>
      `);
      $("ctPublishBtn").addEventListener("click", async () => {
        const wf = state.workflows.find((w) => w.id === $("ctSrcWf")?.value);
        if (!wf) return toast("Select a workflow to publish", true);
        try {
          await api("/api/templates", { method: "POST", body: JSON.stringify({ name: $("ctName").value, category: $("ctCat").value, description: $("ctDesc").value, difficulty: "Intermediate", required_integrations: [], tags: wf.tags || [], nodes: wf.nodes || [], connections: wf.connections || [] }) });
          closeDialog(); toast("Template published"); await loadTemplatesView();
        } catch (err) { toast(err.message, true); }
      });
    });
  }
  if ($("refreshApprovalsBtn")) $("refreshApprovalsBtn").addEventListener("click", loadApprovalsView);
  if ($("addStickyNoteBtn")) $("addStickyNoteBtn").addEventListener("click", addStickyNote);
  if ($("editorVersionsBtn")) $("editorVersionsBtn").addEventListener("click", openVersionsDialog);
  $("secAddVaultBtn").addEventListener("click", openEncryptVaultDialog);
  $("secShareKeysBtn").addEventListener("click", async () => {
    if (!state.unlockedWdek) return toast("Unlock your device keypair first", true);
    try {
      const sec = await api("/api/security/overview");
      const envelopes = await window.RustFlowZK.wrapWorkspaceKeyForMembers(state.unlockedWdek, sec.envelopes || []);
      await api("/api/security/envelopes", { method: "POST", body: JSON.stringify({ key_version: sec.encryption_status.workspace_zk_version || 1, envelopes }) });
      toast(`Shared workspace key with ${envelopes.length} member(s)`);
      await loadSecurityView();
    } catch (err) { toast(err.message, true); }
  });
  $("secRevokeOthersBtn").addEventListener("click", async () => {
    try { const res = await api("/api/security/sessions/revoke-others", { method: "POST" }); toast(`Revoked ${res.revoked_count} session(s)`); await loadSecurityView(); }
    catch (err) { toast(err.message, true); }
  });

  $("workspaceSelect").addEventListener("change", async (e) => { state.workspaceId = e.target.value; localStorage.setItem("rf_workspace_id", state.workspaceId); await bootstrapSession(); toast("Switched workspace"); });
  $("newWorkspaceBtn").addEventListener("click", () => {
    openDialog("Create Workspace", `<div class="form-group"><label class="form-label">Workspace Name</label><input id="dlgWsName" class="input-ctrl full" placeholder="Team Ops" /></div><button id="dlgWsCreate" class="btn btn-primary btn-block" type="button">Create Workspace</button>`);
    $("dlgWsCreate").addEventListener("click", async () => {
      try { const ws = await api("/api/workspaces", { method: "POST", body: JSON.stringify({ name: $("dlgWsName").value }) }); state.workspaceId = ws.id; localStorage.setItem("rf_workspace_id", ws.id); closeDialog(); await bootstrapSession(); toast("Workspace created"); }
      catch (err) { toast(err.message, true); }
    });
  });

  $("authToggleModeBtn").addEventListener("click", () => openAuthModal(state.authMode === "login" ? "register" : "login"));
  $("authSubmitBtn").addEventListener("click", async () => {
    try {
      if (state.authMode === "login") await api("/api/auth/login", { method: "POST", body: JSON.stringify({ email: $("authEmailInput").value, password: $("authPassInput").value }) });
      else { const res = await api("/api/auth/register", { method: "POST", body: JSON.stringify({ name: $("authNameInput").value, email: $("authEmailInput").value, password: $("authPassInput").value }) }); if (res.workspace_id) localStorage.setItem("rf_workspace_id", res.workspace_id); }
      await bootstrapSession(); toast(state.authMode === "login" ? "Signed in" : "Personal workspace created!");
    } catch (err) { toast(err.message, true); }
  });
  $("logoutBtn").addEventListener("click", async () => { await api("/api/auth/logout", { method: "POST" }).catch(() => {}); state.user = null; if (state.sse) state.sse.close(); showLandingMode(); });

  $("sidebarCreateWorkflowBtn").addEventListener("click", startNewWorkflowInEditor);
  $("dashNewWorkflowBtn").addEventListener("click", startNewWorkflowInEditor);
  $("listNewWorkflowBtn").addEventListener("click", startNewWorkflowInEditor);
  $("wfSearchInput").addEventListener("input", renderWorkflowsTable);
  $("wfFilterStatus").addEventListener("change", renderWorkflowsTable);
  $("importWorkflowBtn").addEventListener("click", () => {
    openDialog("Import Workflow JSON", `<div class="form-group"><label class="form-label">Paste Workflow JSON</label><textarea id="dlgImportJson" class="code-textarea" style="min-height:180px;"></textarea></div><button id="dlgImportGo" class="btn btn-primary btn-block" type="button">Import</button>`);
    $("dlgImportGo").addEventListener("click", async () => { try { const parsed = JSON.parse($("dlgImportJson").value); const created = await api("/api/workflows", { method: "POST", body: JSON.stringify({ name: parsed.name || "Imported", description: parsed.description || "", tags: parsed.tags || [], active: false, nodes: parsed.nodes || [], connections: parsed.connections || [], settings: parsed.settings || {} }) }); closeDialog(); toast("Imported"); await openWorkflowInEditor(created.id); } catch (err) { toast("Import failed: " + err.message, true); } });
  });

  $("editorBackBtn").addEventListener("click", () => switchView("workflows"));
  $("editorNameInput").addEventListener("input", (e) => { state.editor.name = e.target.value; markEditorDirty(); });
  $("editorTagsInput").addEventListener("input", (e) => { state.editor.tags = e.target.value.split(",").map((s) => s.trim()).filter(Boolean); markEditorDirty(); });
  $("editorActiveToggle").addEventListener("change", (e) => { state.editor.active = e.target.checked; $("editorActiveLabel").textContent = e.target.checked ? "Active" : "Inactive"; if ($("editorLiveStatusDot")) $("editorLiveStatusDot").classList.toggle("active", e.target.checked); markEditorDirty(); });
  $("editorSaveBtn").addEventListener("click", saveEditorWorkflow);
  $("editorRunBtn").addEventListener("click", executeEditorWorkflow);
  $("modalExecuteBtn").addEventListener("click", executeEditorWorkflow);
  $("undoBtn").addEventListener("click", undoEditor);
  $("redoBtn").addEventListener("click", redoEditor);
  $("openNodeLibraryBtn").addEventListener("click", () => {
    const studio = document.querySelector(".editor-studio-grid");
    if (studio && innerWidth > 960) {
      studio.classList.toggle("lib-collapsed");
      if (!studio.classList.contains("lib-collapsed")) $("nodeSearchInput").focus();
    } else {
      state.editor.pendingConnect = null;
      openNodeLibraryDrawer();
    }
  });
  $("emptyAddFirstNodeBtn").addEventListener("click", () => { state.editor.pendingConnect = null; openNodeLibraryDrawer(); });
  $("emptyAiGenBtn").addEventListener("click", openAiDrawer);
  $("openAiDrawerBtn").addEventListener("click", openAiDrawer);
  $("closeAiDrawerBtn").addEventListener("click", () => $("aiAssistDrawer").classList.add("hidden"));
  $("aiGenerateBtn").addEventListener("click", () => runAiAssist("generate_workflow"));
  $("aiRecommendBtn").addEventListener("click", () => runAiAssist("recommend_nodes"));
  $("aiOptimizeBtn").addEventListener("click", () => runAiAssist("optimize_workflow"));
  $("aiExplainErrBtn").addEventListener("click", () => runAiAssist("explain_error"));
  $("aiGenDocsBtn").addEventListener("click", () => runAiAssist("generate_docs"));
  $("closeNodeLibraryBtn").addEventListener("click", closeNodeLibraryDrawer);
  $("nodeSearchInput").addEventListener("input", (e) => { state.libSearch = e.target.value; renderNodeLibrary(); });

  $("copyWebhookBtn").addEventListener("click", async () => { if (!state.editor.id) return; const url = `${location.origin}/webhook/${state.editor.id}`; try { await navigator.clipboard.writeText(url); } catch { /* ignore */ } toast(`Copied ${url}`); });
  $("exportWorkflowBtn").addEventListener("click", () => {
    const data = JSON.stringify({ name: state.editor.name, description: state.editor.description, tags: state.editor.tags, nodes: state.editor.nodes, connections: state.editor.connections }, null, 2);
    const a = document.createElement("a"); a.href = URL.createObjectURL(new Blob([data], { type: "application/json" })); a.download = `${(state.editor.name || "workflow").toLowerCase().replace(/\s+/g, "-")}.json`; a.click();
  });

  $("canvasViewport").addEventListener("pointerdown", (e) => {
    hideContextMenu();
    if (e.target.closest(".graph-node") || e.target.closest(".sticky-note-card") || e.target.closest(".canvas-bottom-overlay") || e.target.closest(".studio-left-rail") || e.target.closest(".ai-float-drawer") || e.target.closest(".wire-ctrl-g")) return;
    state.editor.selectedNodeId = null; state.editor.selectedWireId = null; renderNodeSelectionClasses(); renderEditorWires(); renderMinimap(); renderRightInspector();
    $("canvasViewport").classList.add("panning");
    const sx = e.clientX, sy = e.clientY, ox = state.editor.panX, oy = state.editor.panY;
    const onMove = (ev) => { state.editor.panX = ox + (ev.clientX - sx); state.editor.panY = oy + (ev.clientY - sy); updateCanvasTransform(); };
    const onUp = () => { $("canvasViewport").classList.remove("panning"); window.removeEventListener("pointermove", onMove); window.removeEventListener("pointerup", onUp); };
    window.addEventListener("pointermove", onMove); window.addEventListener("pointerup", onUp);
  });
  $("canvasViewport").addEventListener("wheel", (e) => {
    e.preventDefault();
    const rect = $("canvasViewport").getBoundingClientRect(), mx = e.clientX - rect.left, my = e.clientY - rect.top;
    const nextZoom = Math.max(0.4, Math.min(1.6, state.editor.zoom * (e.deltaY < 0 ? 1.09 : 0.91)));
    state.editor.panX = mx - ((mx - state.editor.panX) / state.editor.zoom) * nextZoom;
    state.editor.panY = my - ((my - state.editor.panY) / state.editor.zoom) * nextZoom;
    state.editor.zoom = nextZoom; updateCanvasTransform();
  }, { passive: false });
  $("canvasViewport").addEventListener("contextmenu", (e) => { if (!e.target.closest(".graph-node")) { e.preventDefault(); showCanvasContextMenu(e.clientX, e.clientY); } });
  $("canvasMinimap").addEventListener("click", fitView);

  $("zoomInBtn").addEventListener("click", () => { state.editor.zoom = Math.min(1.6, state.editor.zoom * 1.15); updateCanvasTransform(); });
  $("zoomOutBtn").addEventListener("click", () => { state.editor.zoom = Math.max(0.4, state.editor.zoom / 1.15); updateCanvasTransform(); });
  $("fitViewBtn").addEventListener("click", fitView);
  $("tidyLayoutBtn").addEventListener("click", tidyLayout);

  const toggleBottom = () => { const ws = document.querySelector(".editor-workspace"); const hidden = ws.classList.toggle("bottom-hidden"); $("bottomCollapseBtn").textContent = hidden ? "Show" : "Hide"; setTimeout(renderEditorWires, 25); };
  $("bottomCollapseBtn").addEventListener("click", toggleBottom); $("toggleBottomDrawerBtn").addEventListener("click", toggleBottom);

  document.querySelectorAll(".btab").forEach((b) => b.addEventListener("click", () => { document.querySelectorAll(".btab").forEach((x) => x.classList.remove("active")); document.querySelectorAll(".btab-panel").forEach((x) => x.classList.remove("active")); b.classList.add("active"); $(`btab-${b.dataset.btab}`).classList.add("active"); }));
  document.querySelectorAll(".msubtab").forEach((b) => b.addEventListener("click", () => { state.editor.modalSubtab = b.dataset.mtab; renderNodeModal(); }));
  $("modalCloseBtn").addEventListener("click", closeNodeModal); $("nodeModalBackdrop").addEventListener("click", (e) => { if (e.target === $("nodeModalBackdrop")) closeNodeModal(); });
  $("dialogCloseBtn").addEventListener("click", closeDialog); $("dialogBackdrop").addEventListener("click", (e) => { if (e.target === $("dialogBackdrop")) closeDialog(); });

  window.addEventListener("click", (e) => { if (!e.target.closest("#contextMenu")) hideContextMenu(); });
  window.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k" && state.user) { e.preventDefault(); openCommandPalette(); return; }
    if (e.key === "Escape") { closeNodeModal(); closeDialog(); hideContextMenu(); closeNodeLibraryDrawer(); closeAuthModal(); closeCommandPalette(); $("aiAssistDrawer").classList.add("hidden"); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s" && state.view === "editor") { e.preventDefault(); saveEditorWorkflow(); return; }
    const tag = document.activeElement?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (state.view === "editor") {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") { e.preventDefault(); undoEditor(); }
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") { e.preventDefault(); redoEditor(); }
      else if (e.key === "Tab") { e.preventDefault(); openNodeLibraryDrawer(); }
      else if (e.key === "Delete" || e.key === "Backspace") { if (state.editor.selectedWireId) deleteWire(state.editor.selectedWireId); else if (state.editor.selectedNodeId) deleteNode(state.editor.selectedNodeId); }
    }
  });

  $("execStatusFilter").addEventListener("change", loadGlobalExecutions);
  $("refreshExecutionsBtn").addEventListener("click", loadGlobalExecutions);
  $("newCredentialBtn").addEventListener("click", openNewCredentialDialog);
  $("newVariableBtn").addEventListener("click", openNewVariableDialog);
  $("newTableBtn").addEventListener("click", openNewTableDialog);

  $("saveWsSettingsBtn").addEventListener("click", async () => { try { await api(`/api/workspaces/${state.workspaceId}`, { method: "PUT", body: JSON.stringify({ name: $("wsSettingsName").value, settings: JSON.parse($("wsSettingsJson").value || "{}") }) }); await bootstrapSession(); toast("Saved"); } catch (err) { toast(err.message, true); } });
  $("emitManualEventBtn").addEventListener("click", async () => { try { const res = await api("/api/events/emit", { method: "POST", body: JSON.stringify({ event_name: $("manualEventName").value, payload: JSON.parse($("manualEventPayload").value || "{}") }) }); toast(`Triggered ${res.triggered_workflows} workflow(s)`); } catch (err) { toast(err.message, true); } });
  $("newUserBtn").addEventListener("click", () => {
    openDialog("Invite Team Member", `<div class="form-group"><label class="form-label">Name</label><input id="dlgUsrName" class="input-ctrl full" /></div><div class="form-group"><label class="form-label">Email</label><input id="dlgUsrEmail" class="input-ctrl full" type="email" /></div><div class="form-group"><label class="form-label">Password (min 6 chars)</label><input id="dlgUsrPass" class="input-ctrl full" type="password" /></div><div class="form-group"><label class="form-label">Role</label><select id="dlgUsrRole" class="input-ctrl full"><option value="editor">editor</option><option value="admin">admin</option><option value="viewer">viewer</option></select></div><button id="dlgUsrSave" class="btn btn-primary btn-block" type="button">Add to Workspace</button>`);
    $("dlgUsrSave").addEventListener("click", async () => { try { await api("/api/users", { method: "POST", body: JSON.stringify({ name: $("dlgUsrName").value, email: $("dlgUsrEmail").value, password: $("dlgUsrPass").value, role: $("dlgUsrRole").value }) }); closeDialog(); toast("Member added"); await loadSettingsView(); } catch (err) { toast(err.message, true); } });
  });

  bootstrapSession();
})();
