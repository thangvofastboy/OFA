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
      pairTitle: "Pair this phone", pairHelp: "On your computer, run `ofa remote open` and enter the six digits OFA shows.",
      code: "Code", name: "Name this phone", pair: "Pair", overview: "Overview", queue: "Queue", agents: "Agents",
      stop: "Emergency stop", stopHelp: "Turns every autopilot off and clears what waits for approval.",
      forget: "Forget this phone", queueEmpty: "Nothing waits for approval.", agentsEmpty: "No workspaces are shown.",
      approveOff: "Approving from a phone is off. Set allow_approve = true in ofa-remote.toml to turn it on.",
      connections: "Connections", savedTitle: "Saved connections", bookmark: "Bookmark this connection",
      bookmarkName: "Name", bookmarkHelp: "Save this connection to find it again from another OFA address. The address bar keeps no code or token, so you can also bookmark this page in the browser or add it to the home screen.",
      open: "Open", removeSaved: "Remove", thisOne: "This connection", savedNone: "Nothing saved yet.", saved: "Saved",
      approve: "Approve", reject: "Reject", confirmStop: "Turn every autopilot off?", confirmApprove: "Approve this proposal?",
      company: "Company", mode: "Autopilot", waiting: "Waiting", plan: "Last plan", phone: "This phone",
      offline: "Offline", live: "Connected", locked: "Too many tries. Wait a minute.", expired: "Pair this phone again.",
    },
    vi: {
      pairTitle: "Ghép đôi điện thoại này", pairHelp: "Trên máy tính, chạy `ofa remote open` rồi nhập sáu số OFA hiển thị.",
      code: "Mã", name: "Đặt tên cho điện thoại", pair: "Ghép đôi", overview: "Tổng quan", queue: "Hàng chờ", agents: "Agent",
      stop: "Dừng khẩn cấp", stopHelp: "Tắt mọi autopilot và xóa các đề xuất đang chờ duyệt.",
      forget: "Quên điện thoại này", queueEmpty: "Không có gì chờ duyệt.", agentsEmpty: "Chưa có workspace nào.",
      approveOff: "Duyệt từ điện thoại đang tắt. Đặt allow_approve = true trong ofa-remote.toml để bật.",
      connections: "Kết nối", savedTitle: "Kết nối đã lưu", bookmark: "Lưu kết nối này",
      bookmarkName: "Tên", bookmarkHelp: "Lưu kết nối này để mở lại từ địa chỉ OFA khác. Thanh địa chỉ không giữ mã hay token, nên bạn cũng có thể đánh dấu trang này trong trình duyệt hoặc thêm vào màn hình chính.",
      open: "Mở", removeSaved: "Xóa", thisOne: "Kết nối này", savedNone: "Chưa lưu kết nối nào.", saved: "Đã lưu",
      approve: "Duyệt", reject: "Từ chối", confirmStop: "Tắt mọi autopilot?", confirmApprove: "Duyệt đề xuất này?",
      company: "Công ty", mode: "Autopilot", waiting: "Đang chờ", plan: "Kế hoạch gần nhất", phone: "Điện thoại này",
      offline: "Mất kết nối", live: "Đã kết nối", locked: "Thử quá nhiều lần. Chờ một phút.", expired: "Hãy ghép đôi lại.",
    },
  };
  const lang = (navigator.language || "en").toLowerCase().startsWith("vi") ? "vi" : "en";
  const t = (key) => TEXT[lang][key] || TEXT.en[key] || key;
  const $ = (id) => document.getElementById(id);
  let approveAllowed = false;
  let timer = null;

  for (const node of document.querySelectorAll("[data-t]")) node.textContent = t(node.dataset.t);
  document.documentElement.lang = lang;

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
        const link = element("a", null, t("open"));
        link.href = item.url;
        buttons.append(link);
      }
      const remove = element("button", null, t("removeSaved"));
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
    $("bookmark-save").textContent = here ? t("saved") : t("bookmark");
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
    if (view === "home") { refresh(); timer = setInterval(() => { if (!document.hidden) refresh(); }, 4000); }
  }

  function element(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  function row(list, label, value) {
    list.append(element("dt", null, label), element("dd", null, value === null || value === undefined || value === "" ? "—" : String(value)));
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
      row(list, t("phone"), overview.device);
      drawQueue(queue.items || []);
      drawAgents(agents.workspaces || []);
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
      const approve = element("button", null, t("approve"));
      approve.disabled = !approveAllowed;
      approve.addEventListener("click", () => { if (confirm(t("confirmApprove"))) decide(item.id, true); });
      const reject = element("button", null, t("reject"));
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
  show(token() ? "home" : "pair");
  if (linked !== null && /^[0-9]{6}$/.test(linked)) {
    $("code").value = linked;
    pairWith(linked, "");
  }
})();
