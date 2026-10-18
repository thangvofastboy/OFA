"use strict";
// The phone's side of OFA remote control. Everything shown is set with
// textContent, never as HTML, so nothing a repository or an agent wrote can
// run here.
(function () {
  const TOKEN = "ofa.remote.token";
  const TEXT = {
    en: {
      pairTitle: "Pair this phone", pairHelp: "On your computer, run `ofa remote open` and enter the six digits OFA shows.",
      code: "Code", name: "Name this phone", pair: "Pair", overview: "Overview", queue: "Queue", agents: "Agents",
      stop: "Emergency stop", stopHelp: "Turns every autopilot off and clears what waits for approval.",
      forget: "Forget this phone", queueEmpty: "Nothing waits for approval.", agentsEmpty: "No workspaces are shown.",
      approveOff: "Approving from a phone is off. Set allow_approve = true in ofa-remote.toml to turn it on.",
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
    try {
      const data = await call("/api/pair", { code: $("code").value.trim(), name: $("name").value.trim() });
      keep(data.token);
      $("code").value = "";
      show("home");
    } catch (error) { $("pair-error").textContent = error.message; }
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

  show(token() ? "home" : "pair");
})();
