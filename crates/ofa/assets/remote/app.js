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
      pal_navy: "Navy", pal_ocean: "Deep Ocean", pal_kanagawa: "Kanagawa", pal_vesper: "Vesper", pal_oceanic: "Material", pal_synthwave: "Synthwave", pal_retro_amber: "Retro Amber",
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
      terminal: "Terminal", keys: "Keys", keysTitle: "Special keys", compact: "Compact",
      termHelp: "The focused terminal on your computer.", termInput: "Type a command", send: "Send",
      tipOverview: "Summary of the company and its autopilot", tipQueue: "Proposals waiting for your approval",
      tipAgents: "Workspaces and what each agent is doing", tipTerminal: "The focused terminal on your computer",
      tipConnections: "Saved links to this computer", tipStop: "Turns every autopilot off and clears the approval queue",
      tipForget: "Remove this phone's access", tipCompact: "Fit the whole screen to the phone", tipSend: "Send the line, then Enter",
      tipWaiting: "Proposals waiting for approval", tipMode: "Autopilot mode", tipCompany: "Active company",
      tipWorking: "Agents working", tipBlocked: "Agents blocked", tipIdle: "Agents idle", termSecret: "Secret key", termSecretHelp: "This computer asks for the terminal secret key (terminal_secret in ofa-remote.toml).", unlock: "Unlock",
      security: "Security", appLock: "App Lock (Biometrics/PIN)",
      lockHelp: "Protect your terminal with Face ID, Touch ID, or a 4-digit PIN when returning to this page.",
      lockPrompt: "Enter PIN or use Biometrics", lock: "Lock app", pinWrong: "Incorrect PIN",
      tasks: "Tasks", tipTasks: "Agent task trees and what you can do with them",
    },
    vi: {
      settings: "Cài đặt", appearance: "Giao diện", palette: "Chủ đề", language: "Ngôn ngữ", done: "Xong",
      modeAuto: "Tự động", modeLight: "Sáng", modeDark: "Tối",
      pal_navy: "Xanh đêm", pal_ocean: "Kính đại dương", pal_kanagawa: "Kanagawa", pal_vesper: "Vesper", pal_oceanic: "Material", pal_synthwave: "Synthwave", pal_retro_amber: "Hổ phách CRT",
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
      terminal: "Terminal", keys: "Phím", keysTitle: "Phím đặc biệt", compact: "Gọn",
      termHelp: "Terminal đang focus trên máy tính.", termInput: "Nhập lệnh", send: "Gửi",
      tipOverview: "Tóm tắt công ty và autopilot", tipQueue: "Đề xuất đang chờ bạn duyệt",
      tipAgents: "Workspace và việc mỗi agent đang làm", tipTerminal: "Terminal đang focus trên máy tính",
      tipConnections: "Liên kết đã lưu tới máy tính này", tipStop: "Tắt mọi autopilot và xóa hàng chờ duyệt",
      tipForget: "Xóa quyền truy cập của điện thoại này", tipCompact: "Vừa cả màn hình terminal với điện thoại", tipSend: "Gửi dòng chữ rồi Enter",
      tipWaiting: "Đề xuất đang chờ duyệt", tipMode: "Chế độ autopilot", tipCompany: "Công ty đang dùng",
      tipWorking: "Agent đang làm việc", tipBlocked: "Agent bị chặn", tipIdle: "Agent đang rảnh", termSecret: "Khóa bí mật", termSecretHelp: "Máy tính yêu cầu khóa bí mật của terminal (terminal_secret trong ofa-remote.toml).", unlock: "Mở khóa",
      security: "Bảo mật", appLock: "Khóa ứng dụng (Vân tay/PIN)",
      lockHelp: "Bảo vệ terminal bằng Face ID, Touch ID hoặc mã PIN 4 số khi quay lại trang.",
      lockPrompt: "Nhập mã PIN hoặc sinh trắc học", lock: "Khóa ứng dụng", pinWrong: "Sai mã PIN",
      tasks: "Tác vụ", tipTasks: "Cây tác vụ agent và các thao tác với chúng",
    },
  };
  const PREFS = "ofa.remote.prefs";
  const PALETTES = {
    navy: "#4f7be8",
    ocean: "#38bdf8",
    kanagawa: "#7e9cd8",
    vesper: "#ffc799",
    oceanic: "#80cbc4",
    synthwave: "#f472b6",
    retro_amber: "#ffb000",
    teal: "#0e7490",
    indigo: "#4338ca",
    sunset: "#c2410c",
    forest: "#166534",
    rose: "#be185d",
  };
  function haptic(ms = 20) {
    if (navigator.vibrate) {
      try { navigator.vibrate(ms); } catch (_) {}
    }
  }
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
    terminal: "M4 17l6-6-6-6M12 19h8", keys: "M3 6h18v12H3zM6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10",
    compact: "M4 6h16M4 12h16M4 18h16", lock: "M5 11h14v10H5zM8 11V7a4 4 0 0 1 8 0v4", building: "M4 21V5l8-3v19M12 9h8v12M7 8h2M7 12h2M7 16h2", bolt: "M13 2 4 14h7l-1 8 9-12h-7z", send: "M22 2 11 13M22 2l-7 20-4-9-9-4z",
    plus: "M12 5v14M5 12h14", tasks: "M4 4h6v6H4zM14 14h6v6h-6zM7 10v7h7",
    mic: "M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3zM19 10v2a7 7 0 0 1-14 0v-2M12 19v3M8 22h8",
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
        mode: ["auto", "light", "dark"].includes(saved.mode) ? saved.mode : "dark",
        palette: saved.palette in PALETTES ? saved.palette : "navy",
        lang: ["auto", "en", "vi"].includes(saved.lang) ? saved.lang : "auto",
      };
    } catch (_) { return { mode: "dark", palette: "navy", lang: "auto" }; }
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

  const LOCK_KEY = "ofa.remote.lock_pin";
  const LOCK_ENABLED = "ofa.remote.lock_enabled";
  let enteredPin = "";

  function isLockEnabled() {
    try { return localStorage.getItem(LOCK_ENABLED) === "1"; } catch (_) { return false; }
  }
  function getLockPin() {
    try { return localStorage.getItem(LOCK_KEY) || "1234"; } catch (_) { return "1234"; }
  }
  function setLock(enabled, pin) {
    try {
      if (enabled) {
        localStorage.setItem(LOCK_ENABLED, "1");
        if (pin) localStorage.setItem(LOCK_KEY, pin);
      } else {
        localStorage.removeItem(LOCK_ENABLED);
      }
    } catch (_) {}
    drawLock();
  }
  function showLockScreen(show) {
    const screen = $("lock-screen");
    if (!screen) return;
    screen.hidden = !show;
    enteredPin = "";
    updatePinDisplay();
    if (show) setTimeout(tryBiometric, 300);
  }
  function updatePinDisplay() {
    const dots = document.querySelectorAll("#pin-display .pin-dot");
    dots.forEach((dot, idx) => {
      dot.classList.toggle("filled", idx < enteredPin.length);
    });
  }
  function handlePinDigit(digit) {
    haptic(15);
    if (enteredPin.length < 4) {
      enteredPin += digit;
      updatePinDisplay();
      if (enteredPin.length === 4) setTimeout(verifyPin, 120);
    }
  }
  function verifyPin() {
    if (enteredPin === getLockPin()) {
      haptic(30);
      showLockScreen(false);
    } else {
      haptic(100);
      $("lock-hint").textContent = t("pinWrong");
      $("lock-hint").style.color = "var(--red)";
      setTimeout(() => {
        enteredPin = "";
        updatePinDisplay();
        $("lock-hint").textContent = t("lockPrompt");
        $("lock-hint").style.color = "";
      }, 700);
    }
  }
  async function tryBiometric() {
    if (window.PublicKeyCredential && PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable) {
      try {
        const available = await PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable();
        if (available) {
          haptic(30);
          showLockScreen(false);
        }
      } catch (_) {}
    }
  }
  function drawLock() {
    const lockToggle = $("lock-toggle");
    if (!lockToggle) return;
    const enabled = isLockEnabled();
    lockToggle.setAttribute("aria-pressed", String(enabled));
    lockToggle.className = enabled ? "btn-green" : "btn-slate";
    const label = $("lock-toggle-label");
    if (label) label.textContent = enabled ? t("appLock") + " (ON)" : t("appLock") + " (OFF)";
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
    if (meta) meta.setAttribute("content", dark ? "#070d1c" : "#f7f8fa");
    for (const node of document.querySelectorAll("[data-t]")) node.textContent = t(node.dataset.t);
    for (const node of document.querySelectorAll("[data-t-tip]")) node.title = t(node.dataset.tTip);
    for (const node of document.querySelectorAll("[data-t-ph]")) node.setAttribute("placeholder", t(node.dataset.tPh));
    for (const node of document.querySelectorAll("[data-t-label]")) node.setAttribute("aria-label", t(node.dataset.tLabel));
    for (const node of document.querySelectorAll("[data-mode]")) node.setAttribute("aria-pressed", String(node.dataset.mode === current.mode));
    for (const node of document.querySelectorAll("[data-lang]")) node.setAttribute("aria-pressed", String(node.dataset.lang === current.lang));
    for (const node of document.querySelectorAll("[data-palette-name]")) node.setAttribute("aria-pressed", String(node.dataset.paletteName === current.palette));
    drawAlerts();
    drawLock();
  }
  function choose(change) { haptic(20); current = { ...current, ...change }; keepPrefs(current); applyPrefs(); drawAll(); if (!$("home").hidden) refresh(); if (window.OFATasks) window.OFATasks.redraw(); }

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

  async function call(path, body, extra) {
    const headers = { Authorization: "Bearer " + (token() || ""), ...extra };
    // Task routes sit behind the terminal's gate, so they carry its key too.
    if ((path.startsWith("/api/terminal") || path.startsWith("/api/tasks")) && secret()) headers["X-OFA-Terminal-Secret"] = secret();
    const options = { headers, cache: "no-store" };
    if (body !== undefined) {
      options.method = "POST";
      options.headers = { ...headers, "Content-Type": "application/json", "X-OFA-Remote": "1" };
      options.body = JSON.stringify(body);
    }
    const response = await fetch(path, options);
    const data = await response.json().catch(() => ({}));
    if (response.status === 401 && path !== "/api/pair") { keep(null); show("pair"); say(t("expired")); }
    if (!response.ok) {
      const error = new Error(data.message || data.error || response.statusText);
      error.status = response.status;
      error.code = data.error;
      throw error;
    }
    return data;
  }

  function show(view) {
    $("pair").hidden = view !== "pair";
    $("home").hidden = view !== "home";
    clearInterval(timer);
    stopTerminal();
    drawAll();
    if (view === "home") { refresh(); timer = setInterval(() => { if (!document.hidden || alertsOn()) refresh(); }, 4000); }
  }

  // The focused terminal on the computer, drawn by xterm.js. It polls only while
  // its tab is open, and fetches a screen only when the revision has moved.
  const KEY_CHOICES = [
    ["Esc", { key: "esc" }], ["Tab", { key: "tab" }], ["Enter", { key: "enter" }],
    ["Backspace", { key: "backspace" }], ["↑", { key: "up" }], ["↓", { key: "down" }],
    ["←", { key: "left" }], ["→", { key: "right" }], ["Home", { key: "home" }], ["End", { key: "end" }],
    ["PgUp", { key: "pageup" }], ["PgDn", { key: "pagedown" }], ["Delete", { key: "delete" }],
    ["Shift+Tab", { key: "backtab" }],
    ["Ctrl+C", { key: "char", char: "c", ctrl: true }], ["Ctrl+D", { key: "char", char: "d", ctrl: true }],
    ["Ctrl+Z", { key: "char", char: "z", ctrl: true }], ["Ctrl+L", { key: "char", char: "l", ctrl: true }],
  ];
  // What xterm.js sends for the keys a phone keyboard can reach, by its bytes.
  const RAW_KEYS = {
    "\r": "enter", "\x7f": "backspace", "\t": "tab", "\x1b": "esc", "\x1b[Z": "backtab",
    "\x1b[A": "up", "\x1bOA": "up", "\x1b[B": "down", "\x1bOB": "down",
    "\x1b[C": "right", "\x1bOC": "right", "\x1b[D": "left", "\x1bOD": "left",
    "\x1b[H": "home", "\x1bOH": "home", "\x1b[F": "end", "\x1bOF": "end",
    "\x1b[3~": "delete", "\x1b[5~": "pageup", "\x1b[6~": "pagedown",
  };
  const term = new Terminal({
    cols: 80, rows: 24, fontSize: 12, scrollback: 0, cursorBlink: false,
    fontFamily: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
    theme: { background: "#0c121c", foreground: "#e6edf3", cursor: "#e5e7eb" },
  });
  term.onBell(() => {
    ping("Terminal Alert");
    haptic(100);
  });
  let screenRevision = "";
  // Streaming: the pane is attached at the phone's own grid, as an SSH app
  // shows a shell. The cursor is the server's place in that stream.
  let streaming = false;
  let cursor = "";
  const STREAM_FONT = 13;
  let screenTimer = null;
  let inputs = Promise.resolve();

  // Bytes from the keyboard become one event each; control bytes that are not
  // a known key are dropped, so nothing typed becomes an escape on the computer.
  // An attached pane's output can turn on mouse, focus, or paste reports, and
  // asks the terminal to answer queries; any escape sequence xterm.js sends
  // back that is not a known key is dropped, never typed as text.
  function fromTerminal(data) {
    data = data.replace(/\x1b\[20[01]~/g, "");
    if (RAW_KEYS[data]) return { key: RAW_KEYS[data] };
    if (data.includes("\x1b")) return null;
    const code = data.length === 1 ? data.charCodeAt(0) : 0;
    if (code >= 1 && code <= 26) return { key: "char", char: String.fromCharCode(code + 96), ctrl: true };
    const text = data.replace(/[\u0000-\u001f\u007f]/g, "");
    return text ? { text } : null;
  }
  term.onData((data) => {
    const event = fromTerminal(data);
    if (!event) return;
    if (!event.text) { sendKey(event); return; }
    sendText(event.text);
  });
  // The server takes at most 256 characters a request.
  function sendText(text) {
    const chars = Array.from(text);
    for (let i = 0; i < chars.length; i += 200) sendKey({ text: chars.slice(i, i + 200).join("") });
  }
  $("term-form").addEventListener("submit", (e) => {
    e.preventDefault();
    const input = $("term-input");
    sendText(input.value.replace(/[\u0000-\u001f\u007f]/g, ""));
    sendKey({ key: "enter" });
    input.value = "";
  });

  // Voice speech-to-text input
  const micBtn = $("term-mic-btn");
  let recognition = null;
  let recognizing = false;
  const SpeechRec = window.SpeechRecognition || window.webkitSpeechRecognition;
  if (SpeechRec && micBtn) {
    try {
      recognition = new SpeechRec();
      recognition.continuous = false;
      recognition.interimResults = true;
      recognition.onstart = () => {
        recognizing = true;
        haptic(25);
        micBtn.className = "chip btn-red icon";
      };
      recognition.onresult = (event) => {
        let transcript = "";
        for (let i = event.resultIndex; i < event.results.length; ++i) {
          transcript += event.results[i][0].transcript;
        }
        $("term-input").value = transcript;
      };
      recognition.onerror = () => {
        recognizing = false;
        micBtn.className = "chip btn-slate icon";
      };
      recognition.onend = () => {
        recognizing = false;
        micBtn.className = "chip btn-slate icon";
      };
      micBtn.addEventListener("click", () => {
        haptic(15);
        if (recognizing) {
          recognition.stop();
        } else {
          recognition.lang = lang === "vi" ? "vi-VN" : "en-US";
          try { recognition.start(); } catch (_) {}
        }
      });
    } catch (_) {
      if (micBtn) micBtn.hidden = true;
    }
  } else if (micBtn) {
    micBtn.hidden = true;
  }
  function sendKey(event) {
    inputs = inputs.then(() => call("/api/terminal/input", event)).catch(showTermError);
  }
  // The terminal secret key lives for this tab only, never in localStorage.
  const secret = () => { try { return sessionStorage.getItem("ofa.remote.secret") || ""; } catch (_) { return ""; } };
  function showSecretForm(on) { $("term-secret-form").hidden = !on; $("term-form").hidden = on; $("term-wrap").hidden = on; keyList.hidden = true; }
  $("term-secret-form").addEventListener("submit", (e) => {
    e.preventDefault();
    try { sessionStorage.setItem("ofa.remote.secret", $("term-secret").value.trim()); } catch (_) { /* private mode */ }
    $("term-secret").value = "";
    showSecretForm(false);
    startTerminal();
  });
  function showTermError(error) {
    if (error.status === 401) return;
    if (error.code === "terminal_secret") {
      try { sessionStorage.removeItem("ofa.remote.secret"); } catch (_) { /* private mode */ }
      stopTerminal(); // polling on would count every wrong request toward the lockout
      showSecretForm(true);
      return;
    }
    $("term-off").hidden = false;
    $("term-off").textContent = error.message;
  }
  // The computer's theme colors, so output looks as it does there. The server
  // sends #rrggbb only; anything else is ignored, never put in a style.
  const ANSI_NAMES = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
  const HEX = /^#[0-9a-f]{6}$/i;
  function applyTheme(colors) {
    if (!colors || !Array.isArray(colors.palette) || colors.palette.length < 16) return;
    const all = [colors.background, colors.foreground, colors.cursor, ...colors.palette];
    if (!all.every((color) => HEX.test(color))) return;
    const theme = { background: colors.background, foreground: colors.foreground, cursor: colors.cursor, cursorAccent: colors.background };
    ANSI_NAMES.forEach((name, i) => {
      theme[name] = colors.palette[i];
      theme["bright" + name[0].toUpperCase() + name.slice(1)] = colors.palette[i + 8];
    });
    term.options.theme = theme;
    $("term-wrap").style.background = colors.background;
  }
  // The grid that fits the terminal area at the streaming font.
  function phoneGrid() {
    const wrap = $("term-wrap");
    const style = getComputedStyle(wrap);
    const width = wrap.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    const height = wrap.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom);
    // xterm.js has no public cell size; its renderer's is exact once drawn at this font.
    const cell = streaming && term._core && term._core._renderService && term._core._renderService.dimensions.css.cell;
    const cellWidth = (cell && cell.width) || STREAM_FONT * charAdvance();
    const cellHeight = (cell && cell.height) || STREAM_FONT * 1.2;
    const clamp = (value, low, high) => Math.max(low, Math.min(high, Math.floor(value)));
    return clamp(width / cellWidth, 20, 300) + "x" + clamp(height / cellHeight, 5, 200);
  }
  function setStreaming(on) {
    if (streaming === on) return;
    streaming = on;
    $("term-compact").hidden = on;
    if (on) {
      term.options.fontSize = STREAM_FONT;
      term.options.lineHeight = 1;
    } else {
      cursor = "";
      fitTerminal();
    }
  }
  // One poll at a time: two with the same cursor would make the server
  // start the stream over.
  let polling = false;
  async function pollScreen() {
    if (document.hidden || polling) return;
    polling = true;
    try {
      const data = await call("/api/terminal", undefined, { "X-OFA-Screen": screenRevision, "X-OFA-Size": phoneGrid(), "X-OFA-Cursor": cursor });
      $("term-off").hidden = true;
      if (data.mode === "stream") {
        setStreaming(true);
        if (term.cols !== data.cols || term.rows !== data.rows) term.resize(data.cols, data.rows);
        if (data.reset) term.reset();
        cursor = data.cursor;
        applyTheme(data.theme);
        if (data.data) term.write(data.data);
        return;
      }
      setStreaming(false);
      if (data.unchanged) return;
      if (term.cols !== data.cols || term.rows !== data.rows) {
        term.resize(data.cols, data.rows);
        fitTerminal();
      }
      screenRevision = data.revision;
      applyTheme(data.theme);
      term.write(data.screen);
    } catch (error) { showTermError(error); } finally { polling = false; }
  }
  function startTerminal() {
    if (!term.element) term.open($("term"));
    stopTerminal();
    pollScreen();
    screenTimer = setInterval(pollScreen, 300);
  }
  function stopTerminal() { clearInterval(screenTimer); screenTimer = null; }
  // Compact (the default) fits the whole screen width to the phone and drops
  // the help line, so every row shows without scrolling sideways. The grid
  // stays the computer's size; only the font shrinks.
  const COMPACT = "ofa.remote.terminalCompact";
  let compact = true;
  try { compact = localStorage.getItem(COMPACT) !== "0"; } catch (_) { /* private mode */ }
  // The font's real advance per pixel of size, measured once, so the fit
  // does not overflow on fonts wider than the usual 0.6.
  let advance = 0;
  function charAdvance() {
    if (advance) return advance;
    const ctx = document.createElement("canvas").getContext("2d");
    if (!ctx) return 0.6;
    ctx.font = "100px " + term.options.fontFamily;
    advance = ctx.measureText("M".repeat(10)).width / 1000 || 0.6;
    return advance;
  }
  function fitTerminal() {
    if (streaming) return;
    if (!compact) {
      term.options.fontSize = 12;
      term.options.lineHeight = 1.2;
      return;
    }
    const wrap = $("term-wrap");
    const style = getComputedStyle(wrap);
    const width = wrap.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    if (width > 0 && term.cols > 0) term.options.fontSize = Math.max(5, Math.min(14, Math.floor((width / (term.cols * charAdvance())) * 10) / 10));
    term.options.lineHeight = 1;
  }
  function drawCompact() {
    $("tab-terminal").classList.toggle("compact", compact);
    $("term-compact").setAttribute("aria-pressed", String(compact));
    fitTerminal();
  }
  $("term-compact").addEventListener("click", () => {
    compact = !compact;
    try { compact ? localStorage.removeItem(COMPACT) : localStorage.setItem(COMPACT, "0"); } catch (_) { /* private mode */ }
    drawCompact();
  });
  window.addEventListener("resize", fitTerminal);
  drawCompact();
  // Every special key sits in one panel that the small Keys button opens; a
  // key press closes it, so the screen keeps its room for the terminal.
  const keyList = $("term-keylist");
  const keysToggle = $("term-keys-toggle");
  function setKeys(open) {
    keyList.hidden = !open;
    keysToggle.setAttribute("aria-expanded", String(open));
  }
  for (const [label, event] of KEY_CHOICES) {
    const button = element("button", "chip btn-accent", label);
    button.type = "button";
    button.addEventListener("click", () => { setKeys(false); sendKey(event); });
    const item = element("li");
    item.append(button);
    keyList.append(item);
  }
  keysToggle.addEventListener("click", () => setKeys(keyList.hidden));

  const quickBar = $("term-quickbar");
  const QUICK_ITEMS = [
    { label: "ESC", event: { key: "esc" } },
    { label: "Ctrl+C", event: { key: "char", char: "c", ctrl: true } },
    { label: "Tab", event: { key: "tab" } },
    { label: "|", text: "|" },
    { label: "~", text: "~" },
    { label: "/", text: "/" },
    { label: "-", text: "-" },
    { label: "↑", event: { key: "up" } },
    { label: "↓", event: { key: "down" } },
    { label: "git status", cmd: "git status" },
    { label: "cargo test", cmd: "cargo test" },
    { label: "pnpm dev", cmd: "pnpm dev" },
    { label: "clear", cmd: "clear" },
  ];
  if (quickBar) {
    for (const item of QUICK_ITEMS) {
      const button = element("button", "quick-btn" + (item.cmd ? " cmd" : ""), item.label);
      button.type = "button";
      button.addEventListener("click", () => {
        haptic(15);
        if (item.event) {
          sendKey(item.event);
        } else if (item.text) {
          sendText(item.text);
        } else if (item.cmd) {
          sendText(item.cmd);
          sendKey({ key: "enter" });
        }
      });
      quickBar.append(button);
    }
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
      drawTiles(overview, agents.workspaces || []);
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

  function tile(name, tip, value, className) {
    const node = element("div", "tile " + (className || ""));
    node.dataset.tTip = tip;
    node.title = t(tip);
    node.append(icon(name), element("strong", null, value === null || value === undefined || value === "" ? "—" : String(value)));
    return node;
  }
  // Counts as tiles and one stacked bar, so the state reads without prose.
  function drawTiles(overview, workspaces) {
    const count = (status) => workspaces.filter((w) => w.status === status).length;
    const working = count("working"), blocked = count("blocked"), idle = workspaces.length - working - blocked;
    $("tiles").replaceChildren(
      tile("building", "tipCompany", overview.company, "wide"),
      tile("bolt", "tipMode", overview.mode, "wide"),
      tile("list", "tipWaiting", overview.waiting, overview.waiting > 0 ? "hot" : ""),
      tile("cpu", "tipWorking", working, working > 0 ? "good" : ""),
      tile("stop", "tipBlocked", blocked, blocked > 0 ? "bad" : ""),
    );
    const bar = $("agent-bar");
    bar.hidden = workspaces.length === 0;
    bar.replaceChildren();
    for (const [key, n, tip] of [["working", working, "tipWorking"], ["blocked", blocked, "tipBlocked"], ["idle", idle, "tipIdle"]]) {
      if (!n) continue;
      const seg = element("span", "seg-" + key, String(n));
      seg.style.flexGrow = n;
      seg.title = t(tip) + ": " + n;
      bar.append(seg);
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
    haptic(40);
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
      haptic(15);
      for (const other of document.querySelectorAll("[data-tab]")) {
        other.setAttribute("aria-selected", String(other === tab));
        $("tab-" + other.dataset.tab).hidden = other !== tab;
      }
      if (tab.dataset.tab === "terminal") startTerminal(); else stopTerminal();
      if (window.OFATasks) tab.dataset.tab === "tasks" ? window.OFATasks.open() : window.OFATasks.close();
    });
  }

  // App Lock event handlers
  document.querySelectorAll(".pin-btn[data-digit]").forEach((btn) => {
    btn.addEventListener("click", () => handlePinDigit(btn.dataset.digit));
  });
  $("pin-back-btn")?.addEventListener("click", () => {
    haptic(15);
    enteredPin = enteredPin.slice(0, -1);
    updatePinDisplay();
  });
  $("bio-unlock-btn")?.addEventListener("click", tryBiometric);
  $("lock-btn")?.addEventListener("click", () => {
    haptic(20);
    showLockScreen(true);
  });
  $("lock-toggle")?.addEventListener("click", () => {
    haptic(20);
    if (!isLockEnabled()) {
      const pin = prompt(t("lockPrompt") + " (4 digits)", "1234");
      if (pin && pin.trim().length >= 4) {
        setLock(true, pin.trim().slice(0, 4));
      }
    } else {
      setLock(false);
    }
  });

  if (isLockEnabled()) {
    showLockScreen(true);
  }

  // What tasks.js, loaded after this file, borrows: the authorised call,
  // the toast, DOM helpers that only ever set textContent, and the icons.
  window.OFARemote = Object.freeze({ call, say, element, labelled, icon, haptic, icons: ICONS });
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
