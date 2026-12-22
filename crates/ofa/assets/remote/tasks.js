"use strict";
// The agent dispatch hub: the computer's task trees, their progress and the
// actions the phone may take (docs/plans/2026-12-22-task-actions.md). It
// uses the same /api/tasks routes as the Android app and no wider authority:
// cleaning up worktrees only opens the computer's dialog. Every value is set
// with textContent; sizes go through CSS custom properties computed here
// from numbers, never from text the server sent.
(function () {
  const R = window.OFARemote;
  const section = document.getElementById("tab-tasks");
  if (!R || !section) return;
  const { call, say, element, labelled, icon, haptic } = R;
  Object.assign(R.icons, {
    ring: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16",
    xring: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16M9.5 9.5l5 5M14.5 9.5l-5 5",
    pause: "M8 5v14M16 5v14", play: "M7 4l13 8-13 8z",
    retry: "M3 12a9 9 0 1 0 3-6.7M3 4v5h5", msg: "M4 5h16v11H9l-5 4z",
    diff: "M7 3v8M3 7h8M3 17h8M15 3l6 18", broom: "M14 3l-4 9M6 12h10l2 9H4z",
    refresh: "M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7",
  });
  const POLL_MS = 5000;
  // The terminal's secret key, kept for this tab only, as app.js keeps it.
  const SECRET = "ofa.remote.secret";
  const MAX_STEP = 32;
  const MAX_TOTAL = 256;
  const MAX_TEXT = 4096;
  // The header's stacked bar order: what is finished first, then what moves.
  const STATES = ["done", "running", "starting", "awaiting_approval", "queued", "failed", "finished_unreported", "cancelled", "denied"];
  const TERMINAL = new Set(["done", "failed", "finished_unreported", "cancelled", "denied"]);
  // A shape per state, so colour is never the only cue.
  const STATE_ICON = {
    done: "check", running: "bolt", starting: "ring", queued: "ring", awaiting_approval: "bell",
    failed: "xring", finished_unreported: "xring", cancelled: "x", denied: "x",
  };
  const TEXT = {
    en: {
      title: "Agent tasks", refresh: "Refresh", empty: "No agent tasks on this computer yet.",
      truncated: "Only the newest trees are shown.", noTasks: "This OFA has no agent tasks.",
      secretHelp: "Tasks are as private as the terminal. Enter the terminal secret key.", secret: "Secret key", unlock: "Unlock",
      paused: "Paused", supervisor: "Supervisor", wholeTree: "Whole tree:", editLimits: "Edit limits",
      pause: "Pause", resume: "Resume", tidy: "Clean up on computer", cancelTree: "Cancel tree",
      gRunning: "Running at once", gTotal: "Sub-agents in all", gDepth: "Nesting depth",
      budget: "Budget: {0}", noBudget: "No budget", spent: "{0} spent", noSub: "No sub-tasks yet",
      filter: "Filter:", all: "All", open: "Open", failed: "Failed", after: "After #{0}", waiting: "waiting {0}",
      parentOf: "parent #{0}", afterLabel: "Waits for", pick: "Pick a task to see its details", actions: "Task actions",
      approve: "Approve", deny: "Deny", changes: "Review changes", hideChanges: "Hide changes",
      message: "Message agent", retry: "Retry", cancel: "Cancel task", close: "Close",
      msgPh: "Message to agent…", send: "Send", sent: "Sent to the agent",
      agent: "Agent", role: "Role", parent: "Parent", branch: "Branch", worktree: "Worktree", yes: "Yes", none: "None",
      host: "Host", thisMachine: "this machine", otherHost: "another computer (SSH)", reason: "Reason",
      reportStatus: "Report says", subTasks: "Sub-tasks", prompt: "Prompt", report: "Report", noReport: "No report yet.",
      untrusted: "Written by an agent: untrusted text.", loading: "Loading…",
      filesChanged: "{0} files changed", noLines: "Lines not shown: binary, too large or over the budget.",
      confirmApprove: "Approve task #{0}? Its agent starts beyond the tree's limits; the total limit still holds.",
      confirmCancel: "Cancel task #{0}? Its agent stops and its open sub-tasks end. Worktrees are kept.",
      confirmCancelTree: "Cancel the whole tree #{0}? Every open task ends and its agents stop. Worktrees are kept.",
      confirmRetry: "Re-run task #{0} as a new task under the same parent? It runs inside the limits you confirmed; beyond a limit it waits for approval.",
      retried: "Re-run started", stillWaiting: "Approved, but the task still waits: the tree's total limit is used up",
      tidyAsked: "The clean up dialog is open on the computer; confirm there.",
      limitsTitle: "Edit limits of tree #{0}", kindsHelp: "Agent kinds are changed on the computer.",
      budgetLabel: "Budget in dollars (empty: none)", save: "Save limits", dismiss: "Cancel",
      noChange: "Nothing changed.", badLimits: "Use whole numbers: running and depth 1 to 32, total 1 to 256, and a budget of at least 0.",
      raiseNeedsRunning: "Only a running tree's limits can be raised from here; raise them on the computer.",
      confirmRaise: "Raise the limits of tree #{0}?", limitsSaved: "Limits saved",
      limitsChanged: "The limits changed on the computer. These are the new values; check them and save again.",
      noLimits: "This tree has no limits to edit here.", summary: "{0}/{1} done · {2} running · {3} failed",
      s_queued: "Queued", s_awaiting_approval: "Awaiting approval", s_starting: "Starting", s_running: "Running",
      s_done: "Done", s_failed: "Failed", s_finished_unreported: "Ended without report", s_cancelled: "Cancelled", s_denied: "Denied",
      r_dependency_failed: "A task it waited for failed", r_kind_not_allowed: "This agent kind needs approval",
      r_launch_lost: "Its launch never produced an agent", r_max_depth: "Over the depth limit",
      r_max_running: "Over the running limit", r_max_total: "Over the total limit",
      r_parent_ended: "Its parent ended first", r_paused: "The tree is paused; it starts on resume",
      r_profile_not_allowed: "Claude profile not allowed",
      profile: "Claude profile", asked: "{0} (asked)", picked: "{0} (picked)", askedWaiting: "{0} (asked, not started)",
      approveAs: "Approve as", retryAs: "Re-run as", switchTo: "Change profile to", keepProfile: "As asked",
      sameProfile: "Same as before", autoProfile: "Auto: least used", disabledProfile: "{0} (disabled)",
      changeProfile: "Change profile", asProfile: "Claude profile: {0}",
      confirmSwitch: "Restart task #{0}'s agent under Claude profile {1}? Its current step stops, then it resumes its conversation in the same worktree, which is kept.",
      switched: "Agent restarted under {0}",
      profilesLabel: "Profiles sub-agents may use", anyProfile: "None picked: any enabled profile", anyShort: "any",
    },
    vi: {
      title: "Tác vụ agent", refresh: "Làm mới", empty: "Máy tính này chưa có tác vụ agent nào.",
      truncated: "Chỉ hiện các cây mới nhất.", noTasks: "OFA này chưa có tác vụ agent.",
      secretHelp: "Tác vụ riêng tư như terminal. Nhập khóa bí mật của terminal.", secret: "Khóa bí mật", unlock: "Mở khóa",
      paused: "Đã tạm dừng", supervisor: "Giám sát", wholeTree: "Cả cây:", editLimits: "Sửa giới hạn",
      pause: "Tạm dừng", resume: "Tiếp tục", tidy: "Dọn trên máy tính", cancelTree: "Huỷ cả cây",
      gRunning: "Chạy cùng lúc", gTotal: "Tổng số agent con", gDepth: "Độ sâu lồng nhau",
      budget: "Ngân sách: {0}", noBudget: "Không có ngân sách", spent: "đã dùng {0}", noSub: "Chưa có tác vụ con",
      filter: "Lọc:", all: "Tất cả", open: "Đang mở", failed: "Lỗi", after: "Sau #{0}", waiting: "chờ {0}",
      parentOf: "cha #{0}", afterLabel: "Chờ", pick: "Chọn một tác vụ để xem chi tiết", actions: "Thao tác của tác vụ",
      approve: "Duyệt", deny: "Từ chối", changes: "Xem thay đổi", hideChanges: "Ẩn thay đổi",
      message: "Nhắn agent", retry: "Thử lại", cancel: "Huỷ tác vụ", close: "Đóng",
      msgPh: "Nhắn cho agent…", send: "Gửi", sent: "Đã gửi cho agent",
      agent: "Agent", role: "Vai trò", parent: "Tác vụ cha", branch: "Nhánh", worktree: "Worktree", yes: "Có", none: "Không có",
      host: "Máy chạy", thisMachine: "máy này", otherHost: "máy khác (SSH)", reason: "Lý do",
      reportStatus: "Báo cáo ghi", subTasks: "Tác vụ con", prompt: "Yêu cầu", report: "Báo cáo", noReport: "Chưa có báo cáo.",
      untrusted: "Do agent viết: văn bản không đáng tin.", loading: "Đang tải…",
      filesChanged: "{0} tệp thay đổi", noLines: "Không hiện dòng: tệp nhị phân, quá lớn hoặc vượt giới hạn.",
      confirmApprove: "Duyệt tác vụ #{0}? Agent của nó chạy vượt giới hạn của cây; giới hạn tổng vẫn giữ.",
      confirmCancel: "Huỷ tác vụ #{0}? Agent của nó dừng lại và các tác vụ con đang mở kết thúc theo. Worktree được giữ lại.",
      confirmCancelTree: "Huỷ cả cây #{0}? Mọi tác vụ đang mở kết thúc và agent dừng lại. Worktree được giữ lại.",
      confirmRetry: "Chạy lại tác vụ #{0} thành tác vụ mới dưới cùng tác vụ cha? Nó chạy trong giới hạn bạn đã duyệt; vượt giới hạn thì chờ duyệt.",
      retried: "Đã chạy lại", stillWaiting: "Đã duyệt, nhưng tác vụ vẫn chờ: cây tác vụ đã dùng hết giới hạn tổng",
      tidyAsked: "Hộp thoại dọn dẹp đã mở trên máy tính; xác nhận ở đó.",
      limitsTitle: "Sửa giới hạn của cây #{0}", kindsHelp: "Loại agent chỉ đổi được trên máy tính.",
      budgetLabel: "Ngân sách theo đô la (để trống: không có)", save: "Lưu giới hạn", dismiss: "Huỷ",
      noChange: "Không có gì thay đổi.", badLimits: "Dùng số nguyên: chạy cùng lúc và độ sâu từ 1 đến 32, tổng từ 1 đến 256, ngân sách từ 0 trở lên.",
      raiseNeedsRunning: "Chỉ nâng được giới hạn của cây đang chạy từ đây; hãy nâng trên máy tính.",
      confirmRaise: "Nâng giới hạn của cây #{0}?", limitsSaved: "Đã lưu giới hạn",
      limitsChanged: "Giới hạn vừa đổi trên máy tính. Đây là giá trị mới; kiểm tra rồi lưu lại.",
      noLimits: "Cây này không có giới hạn để sửa ở đây.", summary: "{0}/{1} xong · {2} đang chạy · {3} lỗi",
      s_queued: "Đang xếp hàng", s_awaiting_approval: "Chờ duyệt", s_starting: "Đang khởi động", s_running: "Đang chạy",
      s_done: "Xong", s_failed: "Thất bại", s_finished_unreported: "Kết thúc không báo cáo", s_cancelled: "Đã huỷ", s_denied: "Đã từ chối",
      r_dependency_failed: "Một tác vụ nó chờ đã thất bại", r_kind_not_allowed: "Loại agent này cần được duyệt",
      r_launch_lost: "Lần khởi chạy không tạo ra agent nào", r_max_depth: "Vượt giới hạn độ sâu",
      r_max_running: "Vượt giới hạn đang chạy", r_max_total: "Vượt giới hạn tổng",
      r_parent_ended: "Tác vụ cha đã kết thúc trước", r_paused: "Cây đang tạm dừng; nó chạy khi tiếp tục",
      r_profile_not_allowed: "Hồ sơ Claude không được phép",
      profile: "Hồ sơ Claude", asked: "{0} (đã yêu cầu)", picked: "{0} (tự chọn)", askedWaiting: "{0} (đã yêu cầu, chưa chạy)",
      approveAs: "Duyệt với hồ sơ", retryAs: "Chạy lại với hồ sơ", switchTo: "Đổi sang hồ sơ", keepProfile: "Như đã yêu cầu",
      sameProfile: "Như lần trước", autoProfile: "Tự động: ít dùng nhất", disabledProfile: "{0} (đã tắt)",
      changeProfile: "Đổi hồ sơ", asProfile: "Hồ sơ Claude: {0}",
      confirmSwitch: "Khởi động lại agent của tác vụ #{0} với hồ sơ Claude {1}? Bước đang chạy sẽ dừng, rồi nó tiếp tục cuộc hội thoại trong cùng worktree; worktree được giữ lại.",
      switched: "Đã khởi động lại agent với {0}",
      profilesLabel: "Hồ sơ agent con được dùng", anyProfile: "Không chọn: mọi hồ sơ đang bật", anyShort: "bất kỳ",
    },
  };
  const lang = () => (document.documentElement.lang === "vi" ? "vi" : "en");
  const t = (key) => TEXT[lang()][key] || TEXT.en[key] || key;
  const tf = (key, ...args) => t(key).replace(/\{(\d)\}/g, (_, index) => String(args[Number(index)]));
  const stateLabel = (state) => (STATE_ICON[state] ? t("s_" + state) : String(state || ""));
  const reasonLabel = (reason) => (TEXT.en["r_" + reason] ? t("r_" + reason) : String(reason || ""));
  const isOpen = (row) => !TERMINAL.has(row.state);
  const validId = (id) => Number.isSafeInteger(id) && id > 0;
  const clamp = (value) => (Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : 0);
  const agentName = (row) => [row.kind, row.model].filter(Boolean).join(":");
  const money = (micro) => "$" + (Number(micro) / 1e6).toFixed(2);
  // claude-swap's profiles as the computer lists them: names and whether
  // disabled, nothing more. Empty without claude-swap, which hides every
  // profile control.
  const profiles = () => {
    const list = st.data && st.data.defaults && Array.isArray(st.data.defaults.profiles) ? st.data.defaults.profiles : [];
    return list.filter((entry) => entry && typeof entry.name === "string" && entry.name !== "");
  };
  // A profile applies only to a Claude agent on this computer.
  const claudeHere = (row) => row.kind === "claude" && row.local === true;
  // The profile a task runs under, or asked for before it started.
  function profileFact(row) {
    if (row.launch_profile) return tf(row.profile ? "asked" : "picked", row.launch_profile);
    return row.profile ? tf("askedWaiting", row.profile) : "";
  }
  // A picker for `key` ("approve:7", "retry:7", "profile:7"), its choice kept
  // in `st.picks` so a poll's redraw never loses it. `keep` labels the empty
  // choice that sends no profile; without it the first name is the default.
  function profilePick(key, label, keep, skip) {
    const field = element("select");
    field.setAttribute("aria-label", label);
    const choices = keep ? [["", keep]] : [];
    choices.push(["auto", t("autoProfile")]);
    for (const entry of profiles()) {
      if (entry.name === skip) continue;
      choices.push([entry.name, entry.disabled ? tf("disabledProfile", entry.name) : entry.name, entry.disabled]);
    }
    for (const [value, text, disabled] of choices) {
      const option = element("option", null, text);
      option.value = value;
      option.disabled = disabled === true;
      field.append(option);
    }
    // A choice gone from the list, as the profile a switch just moved to,
    // falls back to the default.
    if (st.picks.has(key) && !choices.some(([value, , disabled]) => value === st.picks.get(key) && disabled !== true)) st.picks.delete(key);
    if (!st.picks.has(key)) {
      const first = keep ? "" : (profiles().find((entry) => !entry.disabled && entry.name !== skip) || { name: "auto" }).name;
      st.picks.set(key, first);
    }
    field.value = st.picks.get(key);
    field.addEventListener("change", () => st.picks.set(key, field.value));
    field.addEventListener("click", (event) => event.stopPropagation());
    const box = element("label", "tk-pick", label);
    box.append(field);
    return box;
  }
  // The body of an approve or re-run: the picked profile, or none to keep it.
  const pickBody = (key) => (st.picks.get(key) ? { profile: st.picks.get(key) } : {});
  const pickLine = (key) => (st.picks.get(key) ? "\n\n" + tf("asProfile", st.picks.get(key) === "auto" ? t("autoProfile") : st.picks.get(key)) : "");

  function ago(ms) {
    if (!(ms >= 0)) return "";
    const s = Math.floor(ms / 1000);
    if (s < 60) return s + "s";
    const m = Math.floor(s / 60);
    if (m < 60) return m + "m";
    const h = Math.floor(m / 60);
    return h < 24 ? h + "h " + (m % 60) + "m" : Math.floor(h / 24) + "d " + (h % 24) + "h";
  }
  // How long a task has run: from its start to its end, or to now while open.
  function elapsed(row, now) {
    const from = row.started_at ?? row.created_at;
    return ago((TERMINAL.has(row.state) ? row.updated_at : now) - from);
  }
  function stateIcon(state) {
    const node = icon(STATE_ICON[state] || "ring");
    node.className = "tk-icon " + stateClass(state);
    node.title = stateLabel(state);
    return node;
  }
  // A class only for a state this page knows, so server text never names one.
  const stateClass = (state) => "st-" + (STATE_ICON[state] ? state : "unknown");
  function stateBadge(state) {
    const node = element("span", "badge tk-state " + stateClass(state));
    node.append(stateIcon(state), element("span", null, stateLabel(state)));
    return node;
  }
  function iconButton(name, text, onClick) {
    const node = element("button", "chip icon tk-iconbtn");
    node.type = "button";
    node.title = text;
    node.setAttribute("aria-label", text);
    node.append(icon(name));
    node.addEventListener("click", (event) => { event.stopPropagation(); onClick(); });
    return node;
  }
  function button(className, name, text, onClick) {
    const node = labelled("button", "tk-btn " + (className || ""), name, text);
    node.type = "button";
    node.title = text;
    node.addEventListener("click", (event) => { event.stopPropagation(); onClick(); });
    return node;
  }

  // What the page knows: the last list, the picks and what is open.
  const st = {
    data: null, root: null, selected: null, filter: "all",
    detail: null, detailFor: null, detailKey: "", rev: 0,
    changes: null, draft: "", limits: null, elapsedNode: null,
    timer: null, pending: null, again: false, stopped: "", picks: new Map(),
  };
  let ui = null;
  function build() {
    ui = {
      top: element("div", "tk-top"), error: element("p", "error"), secret: element("form", "tk-secret card"),
      strip: element("div", "tk-strip"), approvals: element("ul", "cards tk-approvals"), head: element("div", "tk-head card"),
      limits: element("form", "tk-limits card"), cols: element("div", "tk-cols"), tree: element("div", "tk-tree"),
      detail: element("aside", "tk-detail card"),
    };
    ui.error.setAttribute("role", "alert");
    ui.error.hidden = true;
    // Nothing shows until the first list arrives.
    for (const part of [ui.secret, ui.strip, ui.approvals, ui.head, ui.limits, ui.cols]) part.hidden = true;
    ui.secret.autocomplete = "off";
    ui.secret.addEventListener("submit", (event) => {
      event.preventDefault();
      const field = ui.secret.querySelector("input");
      try { sessionStorage.setItem(SECRET, field.value.trim()); } catch (_) { /* private mode */ }
      field.value = "";
      ui.secret.hidden = true;
      st.stopped = "";
      load();
    });
    ui.limits.addEventListener("submit", (event) => { event.preventDefault(); saveLimits(); });
    ui.cols.append(ui.tree, ui.detail);
    section.append(ui.top, ui.error, ui.secret, ui.strip, ui.approvals, ui.head, ui.limits, ui.cols);
  }

  // Polling runs only while this view shows on a visible page; a refusal
  // that a retry cannot fix (no terminal access, a wrong key) stops it.
  const home = () => document.getElementById("home");
  const visible = () => !document.hidden && !home().hidden && !section.hidden;
  function open() {
    if (!ui) build();
    home().classList.add("tk-wide");
    st.stopped = "";
    clearInterval(st.timer);
    st.timer = setInterval(() => { if (visible() && !st.stopped) load(); }, POLL_MS);
    load();
  }
  function close() {
    clearInterval(st.timer);
    st.timer = null;
    home().classList.remove("tk-wide");
  }
  document.addEventListener("visibilitychange", () => { if (st.timer && visible() && !st.stopped) load(); });

  // One list call at a time; a call asked for meanwhile runs once after it.
  function load() {
    if (st.pending) { st.again = true; return st.pending; }
    st.pending = (async () => {
      try {
        do {
          st.again = false;
          try {
            st.data = await call("/api/tasks");
            ui.error.hidden = true;
            draw();
          } catch (error) { fail(error); st.again = false; }
        } while (st.again);
      } finally { st.pending = null; }
    })();
    return st.pending;
  }
  function fail(error) {
    if (error.status === 401) return;
    if (error.code === "terminal_secret") {
      try { sessionStorage.removeItem(SECRET); } catch (_) { /* private mode */ }
      // Polling on would count every wrong key toward the lockout.
      st.stopped = "secret";
      drawSecret();
      return;
    }
    if ([403, 404, 503].includes(error.status)) st.stopped = error.code || "off";
    // A 404 on the list is an OFA without the task hub.
    ui.error.textContent = error.status === 404 ? t("noTasks") : error.message;
    ui.error.hidden = false;
  }
  function drawSecret() {
    const field = element("input");
    field.type = "password";
    field.autocomplete = "off";
    field.required = true;
    field.placeholder = t("secret");
    field.setAttribute("aria-label", t("secret"));
    const submit = labelled("button", "btn-accent", "lock", t("unlock"));
    submit.type = "submit";
    ui.secret.replaceChildren(element("p", "muted", t("secretHelp")), field, submit);
    ui.secret.hidden = false;
  }

  // An action on task `id`; the list is read again after it.
  async function act(id, action, body) {
    if (!validId(id)) return null;
    haptic(30);
    try {
      const answer = await call("/api/tasks/" + id + "/" + action, body || {});
      await load();
      return answer || {};
    } catch (error) {
      if (error.code === "terminal_secret") fail(error);
      else if (error.status !== 401) say(error.message);
      return null;
    }
  }

  function draw() {
    if (!ui || !st.data) return;
    const now = Date.now();
    const rows = (Array.isArray(st.data.tasks) ? st.data.tasks : []).filter((row) => row && validId(row.id));
    const byId = new Map(rows.map((row) => [row.id, row]));
    const roots = rows.filter((row) => row.parent_id == null).sort((a, b) => (isOpen(b) - isOpen(a)) || (b.id - a.id));
    if (!roots.some((row) => row.id === st.root)) st.root = roots.length > 0 ? roots[0].id : null;
    const root = byId.get(st.root) || null;
    const tree = root ? rows.filter((row) => row.id === root.id || row.root_id === root.id) : [];
    if (st.selected !== null && !byId.has(st.selected)) st.selected = null;
    drawTop(roots.length === 0);
    drawStrip(roots, rows);
    drawApprovals(rows, byId, now);
    const trees = st.data.trees && typeof st.data.trees === "object" ? st.data.trees : {};
    drawHead(root, tree, root ? trees[String(root.id)] : null, now);
    drawTree(root, tree, now);
    drawDetail(byId, now);
  }

  function drawTop(empty) {
    const refresh = iconButton("refresh", t("refresh"), () => { st.stopped = ""; load(); });
    const nodes = [element("h2", null, t("title")), refresh];
    ui.top.replaceChildren(...nodes);
    if (st.data.truncated) ui.top.append(element("p", "muted tk-wide-line", t("truncated")));
    if (empty) ui.top.append(element("p", "muted tk-wide-line", t("empty")));
  }

  // One chip per root, open roots first; the strip keeps its scroll.
  function drawStrip(roots, rows) {
    const scroll = ui.strip.scrollLeft;
    ui.strip.replaceChildren();
    ui.strip.hidden = roots.length === 0;
    for (const root of roots) {
      const chip = element("button", "chip tk-chip");
      chip.type = "button";
      chip.setAttribute("aria-pressed", String(root.id === st.root));
      chip.title = root.title || "";
      chip.append(stateIcon(root.state), element("span", "tk-mono", "#" + root.id), element("span", "tk-cut", String(root.title || "").slice(0, 32)));
      if (root.paused) chip.append(element("span", "badge tk-paused", t("paused")));
      const waiting = rows.filter((row) => row.root_id === root.id && row.state === "awaiting_approval").length;
      if (waiting > 0) chip.append(element("span", "badge tk-count", String(waiting)));
      chip.addEventListener("click", () => {
        haptic(15);
        st.root = root.id;
        st.selected = null;
        st.draft = "";
        st.limits = null;
        drawLimits();
        draw();
      });
      ui.strip.append(chip);
    }
    ui.strip.scrollLeft = scroll;
  }

  // Every task waiting for approval in any tree, pinned so the strip hides none.
  function drawApprovals(rows, byId, now) {
    // A poll never closes a profile picker the user has open.
    const active = document.activeElement;
    if (active && active.tagName === "SELECT" && ui.approvals.contains(active)) return;
    ui.approvals.replaceChildren();
    for (const row of rows.filter((row) => row.state === "awaiting_approval")) {
      const card = element("li", "card tk-approval");
      const title = element("h3");
      title.append(stateIcon(row.state), element("span", "tk-mono", " #" + row.id + " "), element("span", null, row.title || ""));
      const parent = byId.get(row.parent_id);
      const meta = [agentName(row), row.reason ? reasonLabel(row.reason) : "", tf("waiting", ago(now - row.updated_at)), parent ? tf("parentOf", parent.id) : ""];
      const buttons = element("div", "row");
      buttons.append(button("btn-red", "x", t("deny"), () => act(row.id, "deny")));
      if (profiles().length > 0 && row.kind === "claude") buttons.append(profilePick("approve:" + row.id, t("approveAs"), t("keepProfile")));
      buttons.append(button("tk-primary", "check", t("approve"), () => approve(row)));
      card.append(title, element("div", "muted", meta.filter(Boolean).join(" · ")), buttons);
      ui.approvals.append(card);
    }
    ui.approvals.hidden = ui.approvals.childElementCount === 0;
  }
  async function approve(row) {
    const key = "approve:" + row.id;
    if (!confirm(tf("confirmApprove", row.id) + pickLine(key))) return;
    const answer = await act(row.id, "approve", pickBody(key));
    // An approval can leave it waiting: the tree's total limit still holds.
    if (answer && answer.state === "awaiting_approval") say(t("stillWaiting"));
  }

  // Sub-task counts per state, in the bar's order; the root is not counted.
  function segments(tree) {
    const counts = new Map();
    for (const row of tree) if (row.parent_id != null) counts.set(row.state, (counts.get(row.state) || 0) + 1);
    const known = STATES.filter((state) => counts.get(state)).map((state) => [state, counts.get(state)]);
    const other = [...counts].filter(([state]) => !STATES.includes(state));
    return known.concat(other);
  }

  function drawHead(root, tree, usage, now) {
    ui.head.replaceChildren();
    ui.head.hidden = !root;
    if (!root) return;
    const paused = usage ? usage.paused === true : root.paused === true;
    const title = element("div", "tk-title");
    title.append(stateBadge(root.state), element("span", "tk-mono", "#" + root.id), element("strong", "tk-cut", root.title || ""));
    title.append(element("span", "badge", t("supervisor")));
    if (agentName(root)) title.append(element("span", "badge tk-mono", agentName(root)));
    if (root.launch_profile) title.append(element("span", "badge tk-mono tk-profile", root.launch_profile));
    if (paused) title.append(element("span", "badge tk-paused", t("paused")));
    if (root.branch) title.append(element("span", "muted tk-mono", root.branch));
    title.append(element("span", "muted tk-mono tk-end", elapsed(root, now)));

    const parts = segments(tree);
    const sub = tree.filter((row) => row.parent_id != null);
    const progress = element("div", "tk-progress");
    const left = element("div", "tk-progress-left");
    const bar = element("div", "tk-bar");
    bar.setAttribute("role", "img");
    for (const [state, count] of parts) {
      const part = element("span", "tk-seg " + stateClass(state));
      part.style.setProperty("--n", String(count));
      bar.append(part);
    }
    const legend = element("div", "tk-legend");
    for (const [state, count] of parts) {
      const item = element("span", "tk-legend-item");
      item.append(stateIcon(state), element("span", null, stateLabel(state) + " " + count));
      legend.append(item);
    }
    const counts = new Map(parts);
    const failed = (counts.get("failed") || 0) + (counts.get("finished_unreported") || 0);
    const line = tf("summary", counts.get("done") || 0, sub.length, counts.get("running") || 0, failed);
    bar.setAttribute("aria-label", line);
    if (sub.length === 0) left.append(element("p", "muted", t("noSub")));
    else left.append(bar, legend, element("p", "muted", line));

    const actions = element("div", "tk-tree-actions");
    actions.append(element("span", "muted", t("wholeTree")));
    const live = usage && isOpen(root);
    if (live) {
      actions.append(button("", "settings", t("editLimits"), () => openLimits(root, usage)));
      actions.append(paused
        ? button("", "play", t("resume"), () => act(root.id, "resume"))
        : button("", "pause", t("pause"), () => act(root.id, "pause")));
    }
    actions.append(button("", "broom", t("tidy"), async () => { if (await act(root.id, "tidy")) say(t("tidyAsked")); }));
    if (live) {
      actions.append(button("tk-danger", "stop", t("cancelTree"), () => {
        if (confirm(tf("confirmCancelTree", root.id))) act(root.id, "cancel");
      }));
    }
    progress.append(left, actions);
    ui.head.append(title, progress);
    // An ended tree has no usage entry: its bar and counts, no gauges.
    if (live) ui.head.append(gauges(usage, tree));
  }

  function gauges(usage, tree) {
    const limits = usage.limits && typeof usage.limits === "object" ? usage.limits : {};
    const depth = tree.reduce((most, row) => Math.max(most, Number(row.depth) || 0), 0);
    const spend = Number(usage.spend_micro_usd) || 0;
    const budget = limits.budget_micro_usd;
    const rows = [
      [t("gRunning"), Number(usage.running) || 0, limits.max_running, String],
      [t("gTotal"), Number(usage.total) || 0, limits.max_total, String],
      [t("gDepth"), depth, limits.max_depth, String],
      [budget == null ? t("noBudget") : tf("budget", money(budget)), spend, budget, money],
    ];
    const box = element("div", "tk-gauges");
    for (const [label, value, limit, show] of rows) {
      const gauge = element("div", "tk-gauge");
      const has = Number.isFinite(Number(limit)) && Number(limit) > 0;
      const text = has ? show(value) + " / " + show(Number(limit)) : (show === money ? tf("spent", money(value)) : show(value));
      gauge.append(element("span", "muted", label), element("strong", "tk-mono", text));
      if (has) {
        const meter = element("div", "tk-meter");
        const fill = element("span");
        fill.style.setProperty("--p", String(clamp(value / Number(limit))));
        if (value >= Number(limit)) gauge.classList.add("full");
        meter.append(fill);
        gauge.append(meter);
      }
      box.append(gauge);
    }
    return box;
  }

  // The tree's rows in parent order; rows whose parent is not listed go last.
  function ordered(root, tree) {
    const children = new Map();
    for (const row of tree) {
      if (row.id === root.id) continue;
      const list = children.get(row.parent_id) || [];
      list.push(row);
      children.set(row.parent_id, list);
    }
    const out = [];
    const seen = new Set();
    const walk = (row) => {
      if (seen.has(row.id)) return;
      seen.add(row.id);
      out.push(row);
      for (const child of (children.get(row.id) || []).sort((a, b) => a.id - b.id)) walk(child);
    };
    walk(root);
    for (const row of tree) if (!seen.has(row.id)) out.push(row);
    return out;
  }
  // Ids the filter keeps: matching tasks and their ancestors; null keeps all.
  function kept(tree) {
    if (st.filter === "all") return null;
    const byId = new Map(tree.map((row) => [row.id, row]));
    const want = st.filter === "open" ? isOpen : (row) => row.state === "failed" || row.state === "finished_unreported";
    const keep = new Set();
    for (const row of tree) {
      if (!want(row)) continue;
      for (let node = row; node && !keep.has(node.id); node = byId.get(node.parent_id)) keep.add(node.id);
    }
    return keep;
  }
  // Left and width of a task's run as shares of the tree's span; none
  // before it started.
  function timeBar(row, root, now) {
    if (row.started_at == null) return null;
    const from = Number(root.created_at);
    const to = Math.max(TERMINAL.has(root.state) ? Number(root.updated_at) : now, from + 1);
    const end = TERMINAL.has(row.state) ? Number(row.updated_at) : now;
    const left = clamp((Number(row.started_at) - from) / (to - from));
    return [left, Math.min(clamp((end - Number(row.started_at)) / (to - from)), 1 - left)];
  }

  function drawTree(root, tree, now) {
    ui.tree.replaceChildren();
    ui.cols.hidden = !root;
    if (!root) return;
    const filters = element("div", "tk-filters");
    filters.append(element("span", "muted", t("filter")));
    for (const name of ["all", "open", "failed"]) {
      const chip = element("button", "chip", t(name));
      chip.type = "button";
      chip.setAttribute("aria-pressed", String(st.filter === name));
      chip.addEventListener("click", () => { st.filter = name; draw(); });
      filters.append(chip);
    }
    const list = element("ul", "tk-rows");
    const keep = kept(tree);
    const lowest = tree.reduce((most, row) => Math.min(most, Number(row.depth) || 0), Infinity);
    for (const row of ordered(root, tree)) {
      if (keep && !keep.has(row.id)) continue;
      const item = element("li", "tk-row" + (row.state === "cancelled" || row.state === "denied" ? " tk-faded" : ""));
      item.tabIndex = 0;
      item.setAttribute("role", "button");
      if (row.id === st.selected) item.setAttribute("aria-current", "true");
      item.style.setProperty("--depth", String(Math.min(8, Math.max(0, (Number(row.depth) || 0) - lowest))));
      const name = element("span", "tk-name");
      name.append(element("span", "tk-cut", row.title || ""));
      if (row.role) name.append(element("span", "badge", row.role));
      if (agentName(row)) name.append(element("span", "badge tk-mono", agentName(row)));
      if (row.launch_profile) name.append(element("span", "badge tk-mono tk-profile", row.launch_profile));
      if (row.state === "queued" && validId(row.after_id)) name.append(element("span", "badge tk-after", tf("after", row.after_id)));
      item.append(stateIcon(row.state), element("span", "tk-mono muted", "#" + row.id), name);
      if (taskActions(row).includes("retry")) item.append(button("chip", "retry", t("retry"), () => retry(row)));
      const time = element("span", "tk-time");
      const span = timeBar(row, root, now);
      if (span) {
        const fill = element("span", stateClass(row.state));
        fill.style.setProperty("--l", String(span[0]));
        fill.style.setProperty("--w", String(span[1]));
        time.append(fill);
      }
      item.append(time, element("span", "tk-mono muted tk-elapsed", row.started_at == null ? "" : elapsed(row, now)));
      const pick = () => { haptic(10); st.selected = row.id === st.selected ? null : row.id; st.draft = ""; draw(); };
      item.addEventListener("click", pick);
      item.addEventListener("keydown", (event) => {
        if (event.target === item && (event.key === "Enter" || event.key === " ")) { event.preventDefault(); pick(); }
      });
      list.append(item);
    }
    ui.tree.append(filters, list);
  }

  // The action matrix of the plan, from a list row: the detail pane shows
  // exactly these. A root's re-run needs the start form, which only the
  // computer and the Android app have.
  function taskActions(row) {
    const state = row.state;
    const out = [];
    if (state === "awaiting_approval") out.push("approve", "deny");
    if (row.worktree && row.local && ["running", "done", "failed", "finished_unreported", "cancelled", "denied"].includes(state)) out.push("changes");
    if (state === "running" && row.pane) out.push("message");
    if (state === "running" && claudeHere(row) && profiles().length > 0) out.push("profile");
    if (row.parent_id != null && ["failed", "finished_unreported", "cancelled"].includes(state) && !row.retried) out.push("retry");
    if (!TERMINAL.has(state)) out.push("cancel");
    return out;
  }
  async function retry(row) {
    const key = "retry:" + row.id;
    if (!confirm(tf("confirmRetry", row.id) + pickLine(key))) return;
    if (await act(row.id, "retry", pickBody(key))) say(t("retried"));
  }
  // Restarts a running agent under another profile; the confirm is the
  // user's (AGENTS.md 2026-12-22), and the worktree is kept.
  async function switchProfile(row) {
    const pick = st.picks.get("profile:" + row.id);
    if (!pick) return;
    if (!confirm(tf("confirmSwitch", row.id, pick === "auto" ? t("autoProfile") : pick))) return;
    const answer = await act(row.id, "profile", { profile: pick });
    if (!answer) return;
    const name = typeof answer.profile === "string" && answer.profile ? answer.profile : pick;
    say(tf("switched", name));
  }
  function runAction(name, row) {
    if (name === "approve") approve(row);
    else if (name === "deny") act(row.id, "deny");
    else if (name === "retry") retry(row);
    else if (name === "profile") switchProfile(row);
    else if (name === "cancel") { if (confirm(tf("confirmCancel", row.id))) act(row.id, "cancel"); }
    else if (name === "changes") toggleChanges(row.id);
    else if (name === "message") { const field = ui.detail.querySelector(".tk-message input"); if (field) field.focus(); }
  }
  const ACTION_LOOK = {
    approve: ["check", "approve"], deny: ["x", "deny"], changes: ["diff", "changes"], message: ["msg", "message"],
    retry: ["retry", "retry"], cancel: ["stop", "cancel"], profile: ["refresh", "changeProfile"],
  };

  async function toggleChanges(id) {
    if (st.changes && st.changes.id === id) { st.changes = null; st.rev += 1; draw(); return; }
    st.changes = { id, loading: true, open: new Set() };
    st.rev += 1;
    draw();
    let next;
    try {
      next = { id, data: await call("/api/tasks/" + id + "/changes"), open: new Set() };
    } catch (error) {
      if (error.code === "terminal_secret") fail(error);
      next = { id, error: error.message, open: new Set() };
    }
    if (st.changes && st.changes.id === id) { st.changes = next; st.rev += 1; draw(); }
  }
  async function loadDetail(row) {
    const asked = [row.id, row.updated_at];
    st.detailFor = asked;
    let detail;
    try {
      detail = { id: row.id, updated: row.updated_at, data: await call("/api/tasks/" + row.id) };
    } catch (error) {
      if (error.code === "terminal_secret") fail(error);
      detail = { id: row.id, updated: row.updated_at, error: error.message };
    }
    // An answer to an older pick or version never replaces a newer one.
    if (st.detailFor !== asked) return;
    st.detail = detail;
    st.rev += 1;
    draw();
  }

  // Rebuilt only when the task, the language or what was loaded for it
  // changes, so a poll never wipes a message being typed.
  function drawDetail(byId, now) {
    const row = byId.get(st.selected);
    if (row && !(st.detailFor && st.detailFor[0] === row.id && st.detailFor[1] === row.updated_at)) loadDetail(row);
    const key = JSON.stringify([row || null, lang(), st.rev]);
    // The clock moves on every poll; only its text changes, in place.
    if (key === st.detailKey) { if (row && st.elapsedNode) st.elapsedNode.textContent = elapsed(row, now); return; }
    st.detailKey = key;
    const focused = document.activeElement && ui.detail.contains(document.activeElement) && document.activeElement.tagName === "INPUT";
    ui.detail.classList.toggle("open", !!row);
    if (!row) { ui.detail.replaceChildren(element("p", "muted", t("pick"))); return; }
    const head = element("div", "tk-title");
    head.append(stateBadge(row.state), element("span", "tk-mono", "#" + row.id), element("span", "muted tk-mono tk-end", elapsed(row, now)));
    st.elapsedNode = head.querySelector(".tk-end");
    head.append(iconButton("x", t("close"), () => { st.selected = null; st.draft = ""; draw(); }));
    const parts = [head, element("h3", "tk-detail-title", row.title || "")];
    const meta = [agentName(row), row.role, validId(row.parent_id) ? tf("parentOf", row.parent_id) : "", row.branch].filter(Boolean).join(" · ");
    if (meta) parts.push(element("p", "muted tk-mono", meta));
    const offered = taskActions(row);
    if (offered.length > 0) {
      parts.push(element("h4", null, t("actions")));
      const grid = element("div", "tk-actions");
      offered.forEach((name, index) => {
        const [glyph, label] = ACTION_LOOK[name];
        const text = name === "changes" && st.changes && st.changes.id === row.id ? t("hideChanges") : t(label);
        const look = name === "cancel" ? "tk-danger" : index === 0 ? "tk-primary" : "";
        grid.append(button(look, glyph, text, () => runAction(name, row)));
      });
      parts.push(grid);
      // The profile each offered action starts the agent under.
      if (profiles().length > 0 && row.kind === "claude") {
        if (offered.includes("approve")) parts.push(profilePick("approve:" + row.id, t("approveAs"), t("keepProfile")));
        if (offered.includes("retry")) parts.push(profilePick("retry:" + row.id, t("retryAs"), t("sameProfile")));
      }
      if (offered.includes("profile")) parts.push(profilePick("profile:" + row.id, t("switchTo"), null, row.launch_profile));
    }
    if (offered.includes("message")) parts.push(messageForm(row));
    parts.push(facts(row, byId));
    if (st.changes && st.changes.id === row.id) parts.push(changesView(st.changes));
    parts.push(...texts(row));
    const scroll = ui.detail.scrollTop;
    ui.detail.replaceChildren(...parts);
    ui.detail.scrollTop = scroll;
    if (focused) { const field = ui.detail.querySelector(".tk-message input"); if (field) { field.focus(); field.setSelectionRange(field.value.length, field.value.length); } }
  }

  function messageForm(row) {
    const form = element("form", "tk-message");
    form.autocomplete = "off";
    const field = element("input");
    field.type = "text";
    field.maxLength = MAX_TEXT;
    field.enterKeyHint = "send";
    field.placeholder = t("msgPh");
    field.setAttribute("aria-label", t("msgPh"));
    field.value = st.draft;
    field.addEventListener("input", () => { st.draft = field.value; });
    const send = labelled("button", "btn-accent", "send", t("send"));
    send.type = "submit";
    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      const text = field.value;
      if (!text.trim()) return;
      send.disabled = true;
      const answer = await act(row.id, "message", { text: text.slice(0, MAX_TEXT) });
      send.disabled = false;
      if (answer) { st.draft = ""; field.value = ""; say(t("sent")); }
    });
    form.append(field, send);
    return form;
  }

  function facts(row, byId) {
    const list = element("dl", "tk-facts");
    const add = (label, value) => {
      if (value === null || value === undefined || value === "") return;
      list.append(element("dt", null, label), element("dd", null, String(value)));
    };
    add(t("agent"), [agentName(row), row.effort].filter(Boolean).join(" · "));
    add(t("profile"), profileFact(row));
    add(t("role"), row.role);
    add(t("parent"), validId(row.parent_id) ? "#" + row.parent_id + (byId.get(row.parent_id) ? " " + (byId.get(row.parent_id).title || "") : "") : "");
    if (validId(row.after_id)) add(t("afterLabel"), "#" + row.after_id);
    add(t("branch"), row.branch);
    add(t("worktree"), row.worktree ? t("yes") : t("none"));
    add(t("host"), row.local ? t("thisMachine") : t("otherHost"));
    if (row.reason) add(t("reason"), reasonLabel(row.reason));
    if (row.report_status) add(t("reportStatus"), stateLabel(row.report_status));
    const children = st.detail && st.detail.id === row.id && st.detail.data && Array.isArray(st.detail.data.children) ? st.detail.data.children : [];
    if (children.length > 0) {
      const cell = element("dd", "tk-children");
      for (const child of children) {
        const line = element("div");
        line.append(stateIcon(child.state), element("span", "tk-mono", " #" + child.id + " "), element("span", null, child.title || ""));
        cell.append(line);
      }
      list.append(element("dt", null, t("subTasks")), cell);
    }
    return list;
  }

  // The prompt and the report: data another agent wrote, shown as text.
  function texts(row) {
    const detail = st.detail && st.detail.id === row.id ? st.detail : null;
    if (!detail) return [element("p", "muted", t("loading"))];
    if (detail.error) return [element("p", "error", detail.error)];
    const task = detail.data && detail.data.task ? detail.data.task : {};
    const out = [];
    if (task.prompt) out.push(element("h4", null, t("prompt")), element("pre", "tk-text", String(task.prompt)));
    out.push(element("h4", null, t("report")));
    if (task.report) out.push(element("p", "muted", t("untrusted")), element("pre", "tk-text", String(task.report)));
    else out.push(element("p", "muted", t("noReport")));
    return out;
  }

  const DIFF_KIND = { "+": "add", "-": "del", "@": "hunk", "\\": "note" };
  function changesView(changes) {
    const box = element("div", "tk-changes");
    box.append(element("h4", null, t("changes")));
    if (changes.loading) { box.append(element("p", "muted", t("loading"))); return box; }
    if (changes.error) { box.append(element("p", "error", changes.error)); return box; }
    const files = Array.isArray(changes.data.files) ? changes.data.files : [];
    box.append(element("p", "muted", tf("filesChanged", files.length + (Number(changes.data.more) || 0))));
    for (const file of files) {
      const path = String(file.path || "");
      const item = element("details", "tk-file");
      item.open = changes.open.has(path);
      item.addEventListener("toggle", () => { if (item.open) changes.open.add(path); else changes.open.delete(path); });
      const summary = element("summary");
      summary.append(
        element("span", "tk-mono tk-fstat", String(file.status || "")),
        element("span", "tk-mono tk-cut", path),
        element("span", "tk-mono tk-add", file.added == null ? "" : "+" + file.added),
        element("span", "tk-mono tk-del", file.removed == null ? "" : "−" + file.removed),
      );
      item.append(summary);
      if (Array.isArray(file.lines)) {
        const lines = element("div", "tk-diff");
        for (const line of file.lines) {
          const kind = String(line.kind || " ");
          const prefix = kind === "+" || kind === "-" || kind === " " ? kind : "";
          lines.append(element("div", "tk-line tk-" + (DIFF_KIND[kind] || "ctx"), prefix + String(line.text ?? "")));
        }
        item.append(lines);
      } else item.append(element("p", "muted", t("noLines")));
      box.append(item);
    }
    return box;
  }

  // Limits: the form opens with the values the computer sent, and sends
  // them back as `was`, so a change made meanwhile is refused, not lost.
  function openLimits(root, usage) {
    if (!usage.limits || typeof usage.limits !== "object") { say(t("noLimits")); return; }
    st.limits = limitsForm(root.id, usage.limits);
    drawLimits();
  }
  // The form's state: `was` as sent, and the profiles picked so far. An
  // older OFA sends no `allowed_profiles`: the form then sends none either.
  function limitsForm(root, was) {
    const listed = Array.isArray(was.allowed_profiles) ? was.allowed_profiles.filter((name) => typeof name === "string") : null;
    return { root, was, profiles: listed ? new Set(listed) : null };
  }
  const LIMIT_FIELDS = [["max_running", "gRunning", MAX_STEP], ["max_total", "gTotal", MAX_TOTAL], ["max_depth", "gDepth", MAX_STEP]];
  function drawLimits() {
    if (!ui) return;
    ui.limits.replaceChildren();
    ui.limits.hidden = !st.limits;
    if (!st.limits) return;
    const was = st.limits.was;
    ui.limits.append(element("h3", null, tf("limitsTitle", st.limits.root)));
    for (const [key, label, max] of LIMIT_FIELDS) {
      const field = element("input");
      field.type = "number";
      field.min = "1";
      field.max = String(max);
      field.step = "1";
      field.required = true;
      field.name = key;
      field.inputMode = "numeric";
      field.value = String(was[key] ?? "");
      const name = element("label", null, t(label));
      name.append(field);
      ui.limits.append(name);
    }
    const budget = element("input");
    budget.type = "text";
    budget.name = "budget";
    budget.inputMode = "decimal";
    budget.value = was.budget_micro_usd == null ? "" : String(Number(was.budget_micro_usd) / 1e6);
    const name = element("label", null, t("budgetLabel"));
    name.append(budget);
    const buttons = element("div", "row");
    const save = labelled("button", "btn-accent", "check", t("save"));
    save.type = "submit";
    buttons.append(button("", "x", t("dismiss"), () => { st.limits = null; drawLimits(); }), save);
    ui.limits.append(name, element("p", "muted", t("kindsHelp")));
    const picked = st.limits.profiles;
    // Names the tree lists that claude-swap no longer has stay choosable, so
    // the form never drops them silently.
    const names = [...new Set(profiles().map((entry) => entry.name).concat(picked ? [...picked] : []))].sort();
    if (picked && names.length > 0) {
      const chips = element("div", "tk-profiles");
      chips.setAttribute("role", "group");
      chips.setAttribute("aria-label", t("profilesLabel"));
      for (const profile of names) {
        const chip = element("button", "chip tk-mono", profile);
        chip.type = "button";
        chip.setAttribute("aria-pressed", String(picked.has(profile)));
        chip.addEventListener("click", () => {
          if (picked.has(profile)) picked.delete(profile); else picked.add(profile);
          chip.setAttribute("aria-pressed", String(picked.has(profile)));
        });
        chips.append(chip);
      }
      ui.limits.append(element("label", null, t("profilesLabel")), chips, element("p", "muted", t("anyProfile")));
    }
    ui.limits.append(buttons);
  }
  // Whether `next` allows a profile `old` does not: emptying a list allows
  // any, so it widens; listing names where there were none narrows.
  function widens(old, next) {
    return old.length > 0 && (next.length === 0 || next.some((name) => !old.includes(name)));
  }
  // Whether `next` raises `was`, as the computer decides it: a higher count,
  // a higher budget, a budget taken away, or more Claude profiles allowed.
  function raises(was, next) {
    const counts = LIMIT_FIELDS.some(([key]) => next[key] > Number(was[key]));
    const old = was.budget_micro_usd;
    const budget = old != null && (next.budget_micro_usd == null || next.budget_micro_usd > Number(old));
    const lists = Array.isArray(was.allowed_profiles) && Array.isArray(next.allowed_profiles);
    return counts || budget || (lists && widens(was.allowed_profiles, next.allowed_profiles));
  }
  async function saveLimits() {
    const form = st.limits;
    if (!form) return;
    const was = form.was;
    const value = (key) => Number(ui.limits.querySelector('input[name="' + key + '"]').value);
    const next = { allowed_kinds: Array.isArray(was.allowed_kinds) ? was.allowed_kinds.slice() : [] };
    if (form.profiles) next.allowed_profiles = [...form.profiles].sort();
    for (const [key] of LIMIT_FIELDS) next[key] = value(key);
    const budgetText = ui.limits.querySelector('input[name="budget"]').value.trim().replace(",", ".");
    const dollars = budgetText === "" ? null : Number(budgetText);
    next.budget_micro_usd = dollars === null ? null : Math.round(dollars * 1e6);
    const countsOk = LIMIT_FIELDS.every(([key, , max]) => Number.isInteger(next[key]) && next[key] >= 1 && next[key] <= max);
    if (!countsOk || (dollars !== null && !(Number.isFinite(dollars) && dollars >= 0))) { say(t("badLimits")); return; }
    const showBudget = (micro) => (micro == null ? t("noBudget") : money(micro));
    const lines = LIMIT_FIELDS.filter(([key]) => next[key] !== Number(was[key])).map(([key, label]) => t(label) + ": " + was[key] + " → " + next[key]);
    if ((was.budget_micro_usd ?? null) !== next.budget_micro_usd) lines.push(t("budgetLabel") + ": " + showBudget(was.budget_micro_usd) + " → " + showBudget(next.budget_micro_usd));
    if (next.allowed_profiles) {
      const showList = (list) => (list.length === 0 ? t("anyShort") : list.join(", "));
      const before = was.allowed_profiles.slice().sort();
      if (showList(before) !== showList(next.allowed_profiles)) lines.push(t("profilesLabel") + ": " + showList(before) + " → " + showList(next.allowed_profiles));
    }
    if (lines.length === 0) { say(t("noChange")); return; }
    if (raises(was, next)) {
      const root = (st.data && Array.isArray(st.data.tasks) ? st.data.tasks : []).find((row) => row && row.id === form.root);
      if (!root || root.state !== "running") { say(t("raiseNeedsRunning")); return; }
      if (!confirm(tf("confirmRaise", form.root) + "\n\n" + lines.join("\n"))) return;
    }
    haptic(30);
    try {
      await call("/api/tasks/" + form.root + "/limits", { was, limits: next });
      st.limits = null;
      drawLimits();
      say(t("limitsSaved"));
      load();
    } catch (error) {
      if (error.code === "limits_changed") {
        // Someone changed them meanwhile: show the new values to check again.
        await load();
        const trees = st.data && st.data.trees ? st.data.trees : {};
        const usage = trees[String(form.root)];
        const root = (st.data.tasks || []).find((row) => row && row.id === form.root);
        st.limits = usage && usage.limits && root ? limitsForm(form.root, usage.limits) : null;
        drawLimits();
        say(t("limitsChanged"));
      } else if (error.code === "terminal_secret") fail(error);
      else if (error.status !== 401) say(error.message);
    }
  }

  window.OFATasks = Object.freeze({
    open,
    close,
    redraw() { if (ui && st.data) { draw(); drawLimits(); } },
  });
})();
