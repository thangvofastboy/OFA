"use strict";
// The phone's side of OFA remote control. Everything shown is set with
// textContent, never as HTML, so nothing a repository or an agent wrote can
// run here.
(function () {
  const TOKEN = "ofa.remote.token";
  const SAVED = "ofa.remote.saved";
  const MAX_SAVED = 12;
  const TEXT = {
    en: {
      settings: "Settings", appearance: "Appearance", palette: "Theme", language: "Language", done: "Done",
      modeAuto: "Auto", modeLight: "Light", modeDark: "Dark",
      pal_teal: "Teal", pal_indigo: "Indigo", pal_sunset: "Sunset", pal_forest: "Forest", pal_rose: "Rose",
      pairTitle: "Pair this phone", pairHelp: "On your computer, run “ofa remote open” and enter the six digits OFA shows.",
      code: "Code", name: "Name this phone", pair: "Pair", overview: "Overview", queue: "Queue", agents: "Agents",
      stop: "Emergency stop", stopHelp: "Turns every autopilot off and clears what waits for approval.",
      forget: "Forget this phone", queueEmpty: "Nothing waits for approval.", agentsEmpty: "No workspaces are shown.",
      approveOff: "Approving from a phone is off. Set allow_approve = true in ofa-remote.toml to turn it on.",
      connections: "Connections", savedTitle: "Saved connections", bookmark: "Bookmark this connection",
      bookmarkName: "Name", bookmarkHelp: "Save this connection to find it again from another OFA address. The address bar keeps no code or token, so you can also bookmark this page in the browser or add it to the home screen.",
      open: "Open", removeSaved: "Remove", thisOne: "This connection", savedNone: "Nothing saved yet.", saved: "Saved",
      approve: "Approve", reject: "Reject", confirmStop: "Turn every autopilot off?", confirmApprove: "Approve this proposal?",
      company: "Company", mode: "Autopilot", waiting: "Waiting", plan: "Last plan", digest: "Digest", phone: "This phone",
      offline: "Offline", live: "Connected", locked: "Too many tries. Wait a minute.", expired: "Pair this phone again.",
      alerts: "Alerts", alertsOn: "Turn on alerts", alertsOff: "Turn off alerts",
      alertsHelp: "While this page is open, a new proposal or an agent that stops working shows a message, a count in the tab title, and a vibration. System notifications also need a secure (https) address and your permission. There is no push when the page is closed.",
      alertQueueOne: "New proposal", alertQueueMany: "{n} new proposals",
    },
    vi: {
      settings: "Cài đặt", appearance: "Giao diện", palette: "Chủ đề", language: "Ngôn ngữ", done: "Xong",
      modeAuto: "Tự động", modeLight: "Sáng", modeDark: "Tối",
      pal_teal: "Lục lam", pal_indigo: "Chàm", pal_sunset: "Hoàng hôn", pal_forest: "Rừng", pal_rose: "Hồng",
      pairTitle: "Ghép đôi điện thoại này", pairHelp: "Trên máy tính, chạy “ofa remote open” rồi nhập sáu số OFA hiển thị.",
      code: "Mã", name: "Đặt tên cho điện thoại", pair: "Ghép đôi", overview: "Tổng quan", queue: "Hàng chờ", agents: "Agent",
      stop: "Dừng khẩn cấp", stopHelp: "Tắt mọi autopilot và xóa các đề xuất đang chờ duyệt.",
      forget: "Quên điện thoại này", queueEmpty: "Không có gì chờ duyệt.", agentsEmpty: "Chưa có workspace nào.",
      approveOff: "Duyệt từ điện thoại đang tắt. Đặt allow_approve = true trong ofa-remote.toml để bật.",
      connections: "Kết nối", savedTitle: "Kết nối đã lưu", bookmark: "Lưu kết nối này",
      bookmarkName: "Tên", bookmarkHelp: "Lưu kết nối này để mở lại từ địa chỉ OFA khác. Thanh địa chỉ không giữ mã hay token, nên bạn cũng có thể đánh dấu trang này trong trình duyệt hoặc thêm vào màn hình chính.",
      open: "Mở", removeSaved: "Xóa", thisOne: "Kết nối này", savedNone: "Chưa lưu kết nối nào.", saved: "Đã lưu",
      approve: "Duyệt", reject: "Từ chối", confirmStop: "Tắt mọi autopilot?", confirmApprove: "Duyệt đề xuất này?",
      company: "Công ty", mode: "Autopilot", waiting: "Đang chờ", plan: "Kế hoạch gần nhất", digest: "Tóm tắt", phone: "Điện thoại này",
      offline: "Mất kết nối", live: "Đã kết nối", locked: "Thử quá nhiều lần. Chờ một phút.", expired: "Hãy ghép đôi lại.",
      alerts: "Cảnh báo", alertsOn: "Bật cảnh báo", alertsOff: "Tắt cảnh báo",
      alertsHelp: "Khi trang này đang mở, đề xuất mới hoặc agent vừa dừng làm việc sẽ hiện một thông báo, số đếm trên tiêu đề tab và rung máy. Thông báo hệ thống còn cần địa chỉ an toàn (https) và quyền của bạn. Không có thông báo đẩy khi đã đóng trang.",
      alertQueueOne: "Đề xuất mới", alertQueueMany: "{n} đề xuất mới",
    },
  };
  const PREFS = "ofa.remote.prefs";
  const PALETTES = { teal: "#0f766e", indigo: "#4338ca", sunset: "#c2410c", forest: "#166534", rose: "#be185d" };
  const ICONS = {
    check: "M20 6 9 17l-5-5", x: "M18 6 6 18M6 6l12 12", open: "M14 3h7v7M10 14 21 3M21 14v7H3V3h7",
    bookmark: "M6 3h12v18l-6-4-6 4z", trash: "M3 6h18M8 6V3h8v3M6 6l1 15h10l1-15",
    stop: "M8 2h8l6 6v8l-6 6H8l-6-6V8zM9 9h6v6H9z", phone: "M7 2h10v20H7zM11 18h2",
    home: "M3 11 12 3l9 8M5 10v11h14V10", list: "M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01",
    cpu: "M6 6h12v12H6zM9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4",
    link: "M10 14a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-1 1M14 10a5 5 0 0 0-7 0l-3 3a5 5 0 0 0 7 7l1-1",
    settings: "M4 6h10M18 6h2M4 12h2M10 12h10M4 18h12M20 18h0M14 4v4M6 10v4M16 16v4",
    sun: "M12 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10M12 1v2M12 21v2M4 4l1.5 1.5M18.5 18.5 20 20M1 12h2M21 12h2M4 20l1.5-1.5M18.5 5.5 20 4",
    moon: "M21 13A9 9 0 1 1 11 3a7 7 0 0 0 10 10z", globe: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18",
    bell: "M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9M10 21h4",
    auto: "M12 3a9 9 0 1 0 0 18zM12 3v18", logout: "M9 3H4v18h5M16 17l5-5-5-5M21 12H9",
  };
  function icon(name) {
    const node = document.createElement("i");
    node.dataset.i = name;
    fill(node);
    return node;
  }
  function fill(node) {
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", ICONS[node.dataset.i] || "");
    svg.append(path);
    node.replaceChildren(svg);
  }
  function prefs() {
    try {
      const saved = JSON.parse(localStorage.getItem(PREFS) || "{}");
      return {
        mode: ["auto", "light", "dark"].includes(saved.mode) ? saved.mode : "auto",
        palette: saved.palette in PALETTES ? saved.palette : "teal",
        lang: ["auto", "en", "vi"].includes(saved.lang) ? saved.lang : "auto",
      };
    } catch (_) { return { mode: "auto", palette: "teal", lang: "auto" }; }
  }
  function keepPrefs(next) { try { localStorage.setItem(PREFS, JSON.stringify(next)); } catch (_) { /* private mode */ } }
  const $ = (id) => document.getElementById(id);
  let current = prefs();
  let lang = "en";
  const t = (key) => TEXT[lang][key] || TEXT.en[key] || key;
  let approveAllowed = false;
  let timer = null;
  const ALERTS = "ofa.remote.alerts";
  let seen = null;
  let unread = 0;
  function alertsOn() { try { return localStorage.getItem(ALERTS) === "1"; } catch (_) { return false; } }
  function keepAlerts(on) {
    try { on ? localStorage.setItem(ALERTS, "1") : localStorage.removeItem(ALERTS); } catch (_) { /* private mode */ }
  }
  function drawAlerts() {
    const on = alertsOn();
    $("alerts-toggle").setAttribute("aria-pressed", String(on));
    $("alerts-label").textContent = on ? t("alertsOff") : t("alertsOn");
  }
  // A message in the page always; when the page is hidden also a count in
  // the tab title, a vibration, and a system notification if one was allowed.
  function ping(body) {
    say(body);
    if (!document.hidden) return;
    unread += 1;
    document.title = "(" + unread + ") OFA Remote";
    if (navigator.vibrate) navigator.vibrate(150);
    if (window.Notification && Notification.permission === "granted") {
      try { new Notification("OFA", { body, tag: "ofa-remote" }); } catch (_) { /* not allowed here */ }
    }
  }
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) { unread = 0; document.title = "OFA Remote"; }
  });
  // Compares this look with the last: new proposals, and agents that were
  // working and no longer are. The first look only records.
  function watch(items, workspaces) {
    const next = { ids: new Set(items.map((item) => item.id)), status: new Map(workspaces.map((workspace) => [workspace.label, workspace.status])) };
    if (seen && alertsOn()) {
      const fresh = items.filter((item) => !seen.ids.has(item.id));
      const news = [];
      if (fresh.length === 1) news.push(t("alertQueueOne") + ": " + fresh[0].label);
      else if (fresh.length > 1) news.push(t("alertQueueMany").replace("{n}", String(fresh.length)));
      for (const workspace of workspaces) {
        if (seen.status.get(workspace.label) === "working" && workspace.status !== "working") news.push(workspace.label + ": " + workspace.status);
      }
      if (news.length > 0) ping(news.join(" · "));
    }
    seen = next;
  }

  function applyPrefs() {
    const root = document.documentElement;
    lang = current.lang === "auto" ? ((navigator.language || "en").toLowerCase().startsWith("vi") ? "vi" : "en") : current.lang;
    root.lang = lang;
    current.mode === "auto" ? root.removeAttribute("data-theme") : root.setAttribute("data-theme", current.mode);
    root.setAttribute("data-palette", current.palette);
    const dark = current.mode === "dark" || (current.mode === "auto" && matchMedia("(prefers-color-scheme: dark)").matches);
    const meta = document.querySelector('meta[name="theme-color"]');
    if (meta) meta.setAttribute("content", dark ? "#0e131b" : "#f6f5f1");
    for (const node of document.querySelectorAll("[data-t]")) node.textContent = t(node.dataset.t);
    for (const node of document.querySelectorAll("[data-t-label]")) node.setAttribute("aria-label", t(node.dataset.tLabel));
    for (const node of document.querySelectorAll("[data-mode]")) node.setAttribute("aria-pressed", String(node.dataset.mode === current.mode));
    for (const node of document.querySelectorAll("[data-lang]")) node.setAttribute("aria-pressed", String(node.dataset.lang === current.lang));
    for (const node of document.querySelectorAll("[data-palette-name]")) node.setAttribute("aria-pressed", String(node.dataset.paletteName === current.palette));
    drawAlerts();
  }
  function choose(change) { current = { ...current, ...change }; keepPrefs(current); applyPrefs(); drawAll(); if (!$("home").hidden) refresh(); }

  for (const node of document.querySelectorAll("i[data-i]")) fill(node);
  const swatches = $("palettes");
  for (const name of Object.keys(PALETTES)) {
    const button = element("button", "btn-accent");
    button.dataset.paletteName = name;
    const dot = element("span", "dot");
    dot.style.setProperty("--sw", PALETTES[name]);
    button.append(dot, element("span", null, ""));
    button.lastChild.dataset.t = "pal_" + name;
    button.addEventListener("click", () => choose({ palette: name }));
    swatches.append(button);
  }
  for (const node of document.querySelectorAll("[data-mode]")) node.addEventListener("click", () => choose({ mode: node.dataset.mode }));
  for (const node of document.querySelectorAll("[data-lang]")) node.addEventListener("click", () => choose({ lang: node.dataset.lang }));
  let before = "pair";
  $("open-settings").addEventListener("click", () => {
    if (!$("settings").hidden) { $("close-settings").click(); return; }
    before = $("home").hidden ? "pair" : "home";
    $("pair").hidden = true; $("home").hidden = true; $("settings").hidden = false;
  });
  $("close-settings").addEventListener("click", () => { $("settings").hidden = true; $(before).hidden = false; });

  function token() { try { return localStorage.getItem(TOKEN); } catch (_) { return null; } }
  function keep(value) {
    try { value ? localStorage.setItem(TOKEN, value) : localStorage.removeItem(TOKEN); } catch (_) { /* private mode */ }
  }
  // Saved connections: other OFA addresses to open again. Each address is its
  // own origin with its own token, so this keeps only a name and a link.
  function saved() {
    try {
      const list = JSON.parse(localStorage.getItem(SAVED) || "[]");
      return Array.isArray(list) ? list.filter((item) => item && typeof item.name === "string" && typeof item.url === "string" && /^https?:\/\//.test(item.url)).slice(0, MAX_SAVED) : [];
    } catch (_) { return []; }
  }
  function keepSaved(list) { try { localStorage.setItem(SAVED, JSON.stringify(list.slice(0, MAX_SAVED))); } catch (_) { /* private mode */ } }
  function saveConnection(name) {
    const url = location.origin;
    const rest = saved().filter((item) => item.url !== url);
    keepSaved([{ name: (name || location.host).slice(0, 40), url }, ...rest]);
  }
  function drawConnections(list) {
    list.replaceChildren();
    const items = saved();
    if (items.length === 0) { list.append(element("li", "muted", t("savedNone"))); }
    for (const item of items) {
      const card = element("li", "card");
      card.append(element("h3", null, item.name), element("div", "muted", item.url));
      const buttons = element("div", "row");
      if (item.url === location.origin) {
        card.append(element("span", "badge working", t("thisOne")));
      } else {
        const link = labelled("a", "btn btn-blue", "open", t("open"));
        link.href = item.url;
        buttons.append(link);
      }
      const remove = labelled("button", "btn-red", "trash", t("removeSaved"));
      remove.addEventListener("click", () => { keepSaved(saved().filter((other) => other.url !== item.url)); drawAll(); });
      buttons.append(remove);
      card.append(buttons);
      list.append(card);
    }
  }
  function drawAll() {
    drawConnections($("connections"));
    drawConnections($("connections-pair"));
    $("saved-pair").hidden = saved().length === 0;
    const here = saved().some((item) => item.url === location.origin);
    $("bookmark-save").disabled = here;
    $("bookmark-label").textContent = here ? t("saved") : t("bookmark");
  }

  function phoneName() {
    const agent = navigator.userAgent || "";
    if (/iPad/.test(agent)) return "iPad";
    if (/iPhone/.test(agent)) return "iPhone";
    if (/Android/.test(agent)) return "Android phone";
    return "Phone";
  }

  function say(text) {
    const box = $("message");
    box.textContent = text || "";
    box.hidden = !text;
    if (text) setTimeout(() => { if (box.textContent === text) box.hidden = true; }, 6000);
  }

  async function call(path, body) {
    const headers = { Authorization: "Bearer " + (token() || "") };
    const options = { headers, cache: "no-store" };
    if (body !== undefined) {
      options.method = "POST";
      options.headers = { ...headers, "Content-Type": "application/json", "X-OFA-Remote": "1" };
      options.body = JSON.stringify(body);
    }
    const response = await fetch(path, options);
    const data = await response.json().catch(() => ({}));
    if (response.status === 401 && path !== "/api/pair") { keep(null); show("pair"); say(t("expired")); }
    if (!response.ok) { const error = new Error(data.message || data.error || response.statusText); error.status = response.status; throw error; }
    return data;
  }

  function show(view) {
    $("pair").hidden = view !== "pair";
    $("home").hidden = view !== "home";
    clearInterval(timer);
    drawAll();
    if (view === "home") { refresh(); timer = setInterval(() => { if (!document.hidden || alertsOn()) refresh(); }, 4000); }
  }

  function element(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  function labelled(tag, className, name, text) {
    const node = element(tag, className);
    node.append(icon(name), element("span", null, text));
    return node;
  }

  function row(list, label, value) {
    const cell = element("dd", null, value === null || value === undefined || value === "" ? "—" : String(value));
    list.append(element("dt", null, label), cell);
    return cell;
  }

  async function refresh() {
    try {
      const [overview, queue, agents] = await Promise.all([call("/api/overview"), call("/api/queue"), call("/api/agents")]);
      approveAllowed = overview.approve === true;
      $("status").textContent = t("live");
      $("status").className = "live";
      const list = $("overview");
      list.replaceChildren();
      row(list, t("company"), overview.company);
      row(list, t("mode"), overview.mode);
      row(list, t("waiting"), overview.waiting);
      row(list, t("plan"), overview.summary);
      if (overview.digest) row(list, t("digest"), overview.digest).className = "digest";
      row(list, t("phone"), overview.device);
      drawQueue(queue.items || []);
      drawAgents(agents.workspaces || []);
      watch(queue.items || [], agents.workspaces || []);
    } catch (error) {
      $("status").textContent = t("offline");
      $("status").className = "";
      if (error.status === 429) say(t("locked"));
    }
  }

  function drawQueue(items) {
    const list = $("queue");
    list.replaceChildren();
    $("queue-empty").hidden = items.length > 0;
    $("approve-off").hidden = approveAllowed || items.length === 0;
    for (const item of items) {
      const card = element("li", "card");
      card.append(element("h3", null, item.label));
      if (item.issue) card.append(element("div", null, item.issue));
      card.append(element("div", "muted", item.reason));
      const meta = [item.repo, item.member, item.persona].filter(Boolean).join(" · ");
      if (meta) card.append(element("div", "muted", meta));
      const buttons = element("div", "row");
      const approve = labelled("button", "btn-green", "check", t("approve"));
      approve.disabled = !approveAllowed;
      approve.addEventListener("click", () => { if (confirm(t("confirmApprove"))) decide(item.id, true); });
      const reject = labelled("button", "btn-red", "x", t("reject"));
      reject.addEventListener("click", () => decide(item.id, false));
      buttons.append(approve, reject);
      card.append(buttons);
      list.append(card);
    }
  }

  function drawAgents(workspaces) {
    const list = $("agents");
    list.replaceChildren();
    $("agents-empty").hidden = workspaces.length > 0;
    for (const workspace of workspaces) {
      const card = element("li", "card");
      card.append(element("h3", null, workspace.label));
      const status = element("span", "badge " + workspace.status, workspace.status);
      card.append(status);
      if (workspace.branch) card.append(element("div", "muted", workspace.branch));
      list.append(card);
    }
  }

  async function decide(id, approve) {
    try { await call("/api/decide", { ids: [id], approve }); await refresh(); } catch (error) { say(error.message); }
  }

  $("pair-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    $("pair-error").textContent = "";
    await pairWith($("code").value.trim(), $("name").value.trim());
  });
  async function pairWith(code, name) {
    try {
      const data = await call("/api/pair", { code, name: name || phoneName() });
      keep(data.token);
      saveConnection(name);
      $("code").value = "";
      show("home");
    } catch (error) { $("pair-error").textContent = error.message; }
  }
  $("bookmark-form").addEventListener("submit", (event) => {
    event.preventDefault();
    saveConnection($("bookmark-name").value.trim());
    drawAll();
  });
  $("alerts-toggle").addEventListener("click", async () => {
    const turnOn = !alertsOn();
    keepAlerts(turnOn);
    if (turnOn && window.isSecureContext && window.Notification && Notification.permission === "default") {
      try { await Notification.requestPermission(); } catch (_) { /* the page still alerts */ }
    }
    drawAlerts();
  });
  $("stop").addEventListener("click", async () => {
    if (!confirm(t("confirmStop"))) return;
    try { const data = await call("/api/stop", {}); say(data.message || "OK"); await refresh(); } catch (error) { say(error.message); }
  });
  $("forget").addEventListener("click", async () => {
    try { await call("/api/unpair", {}); } catch (_) { /* already gone */ }
    keep(null);
    show("pair");
  });
  for (const tab of document.querySelectorAll("[data-tab]")) {
    tab.addEventListener("click", () => {
      for (const other of document.querySelectorAll("[data-tab]")) {
        other.setAttribute("aria-selected", String(other === tab));
        $("tab-" + other.dataset.tab).hidden = other !== tab;
      }
    });
  }

  // A pairing link carries the code in the fragment. Take it out of the
  // address bar at once, so a bookmark or a shared link never holds it.
  const linked = new URLSearchParams(location.hash.slice(1)).get("code");
  if (linked !== null) history.replaceState(null, "", location.pathname);
  $("bookmark-name").value = location.host;
  applyPrefs();
  show(token() ? "home" : "pair");
  if (linked !== null && /^[0-9]{6}$/.test(linked)) {
    $("code").value = linked;
    pairWith(linked, "");
  }
})();
