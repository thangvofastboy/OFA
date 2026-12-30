# Định hướng multi-agent

OFA chuyển trọng tâm sang **điều phối nhiều agent**: không chỉ hiển thị
terminal của daemon Herdr, mà tổ chức các agent thành một "công ty" có sơ đồ,
vai trò, ngân sách, quy trình duyệt và chế độ tự chạy. Mọi thứ chạy cục bộ trong
ứng dụng; daemon Herdr vẫn sở hữu tiến trình agent và terminal.

Tài liệu này là kế hoạch triển khai. Mỗi giai đoạn build, test và phát hành được
độc lập.

## Nguyên tắc

- **Không thêm server hay runtime.** Công ty là hồ sơ cục bộ; SSO nằm ngoài phạm
  vi (mỗi công ty có thể gắn một tài khoản GitHub đã đăng nhập).
- **Không đụng vào cơ sở dữ liệu của agent-launcher.** `orchestrator/store.rs`
  ghi `state.sqlite3` theo hợp đồng chung (`docs/orchestrator.md`). Dữ liệu mới
  (timeline, chi phí, trạng thái duyệt, autopilot) nằm trong **ledger riêng** của
  OFA, khoá theo `runs.id` và UUID của kho mã.
- **Một điểm kiểm soát duy nhất.** Mọi hành động agent do app thực hiện
  (dispatch, gửi prompt, merge) phải có một `Grant` từ `policy::authorize`.
  `orchestrator/actions.rs::perform` và `pr_actions.rs` không biên dịch được nếu
  thiếu `Grant`.
- **Không chặn UI thread.** Quét chi phí, ledger, ghi TOML và đồng bộ autopilot
  chạy trên worker hoặc background executor.

## Mô hình dữ liệu

**Công ty** — mỗi công ty một tệp `companies/<slug>.toml` cạnh cấu hình GUI, sửa
bằng `toml_edit` để giữ comment. Công ty đang chọn lưu qua `state_file.rs`.

```rust
// crates/ofa/src/company/model.rs
struct Company { slug, name, github_account, repos: Vec<RepoRule>, roles: Vec<Role>,
    agents: Vec<Member>, budgets: Budgets, routines: Vec<Routine>,
    autopilot: AutopilotPolicy, goal: Option<String> }
struct RepoRule { path_or_remote, protected: Vec<BranchGlob>, goal: Option<String> }
struct Role { id, name, permissions: Permissions }
struct Permissions { dispatch: bool, review: bool, push: PushScope, merge: bool,
    spend_cap_usd: Option<f64> }
struct Member { id, name, role, reports_to: Option<MemberId>, persona, kind: AgentKind,
    model: Option<String>, host: Option<HostId> }
struct Budgets { soft_usd, hard_usd, period, per_run_hard_usd }
struct Routine { name, cron: CronSpec, template: DispatchTemplate, enabled }
struct AutopilotPolicy { max_concurrent, allow_merge, merge_method, ready_labels }
```

**Ma trận quyền tự động** — mỗi công ty (và từng kho mã, nếu muốn ghi đè) đặt
cho từng loại hành động một trong ba mức:

| Mức | Ý nghĩa |
|---|---|
| `auto` | App/agent tự làm, chỉ ghi vào timeline |
| `confirm` | App mở hộp thoại, bạn phải xác nhận mới làm |
| `deny` | Không bao giờ làm |

Các hành động: `dispatch` (giao việc), `send_prompt`, `create_fix_task`,
`run_checks`, `run_e2e`, `run_code_review`, `push_branch`, `open_pr`, `merge`, `close_issue`,
`stop_agent`, `delete_worktree`, `spend_over_soft_budget`. Mặc định an toàn:
đọc và chạy kiểm tra là `auto`, ghi ra ngoài (push, PR, merge, xóa) là `confirm`.
Autopilot ở chế độ **có giám sát** (xem "Chế độ tự chạy") không tự làm hành
động nào, kể cả ở mức `auto`: mọi đề xuất vào hàng chờ duyệt và chỉ chạy khi bạn
duyệt, với tư cách người dùng, nên `deny` vẫn chặn và `confirm` được coi là đã
xác nhận bằng chính lần duyệt đó. Chế độ `auto` chỉ tự duyệt đề xuất có mọi hành
động ở mức `auto`.

```toml
[permissions]
dispatch = "auto"
run_checks = "auto"
run_e2e = "auto"
run_code_review = "auto"
create_fix_task = "auto"
push_branch = "confirm"
merge = "confirm"
delete_worktree = "deny"

[repos."~/src/shop".permissions]
merge = "auto"   # ghi đè cho riêng kho này
```

Để không bắt đầu từ tệp trống, `ofa company templates` liệt kê các mẫu (nhiều nhất là
nhóm lập trình như `dev`, `dev-fullstack`, `dev-backend`, `dev-mobile`,
`dev-devops`, `dev-qa`, `dev-security`, `dev-data`; cùng các ngành khác như
`marketing`, `seo`, `support`, `sales`, `content`, `research`) và `ofa company init MẪU --name TÊN` ghi một tệp công ty mới
có sẵn vai trò, agent, một handoff và ngân sách để bạn sửa; lệnh không bao giờ
ghi đè tệp có sẵn.

Khi nạp, tệp được kiểm tra: sơ đồ tổ chức không có vòng, vai trò được tham chiếu
phải tồn tại, model hợp lệ. Chưa có công ty nào thì app dùng ngầm công ty
"Mặc định", nên hành vi hiện tại không đổi.

Tệp nằm ở `<thư mục cấu hình>/herdr/companies/<slug>.toml`; slug là chữ thường,
số, `-` và `_`, và `default` dành cho công ty ngầm. Khoá lạ bị từ chối để lỗi gõ
không bị bỏ qua âm thầm. Vai trò và thành viên là mảng bảng:

```toml
name = "Shop"
goal = "Ship a fast storefront"
review_gate = true        # merge chỉ khi run đã Approved (mặc định false)

[budgets]
soft_usd = 50
hard_usd = 100
period = "month"          # day | week | month
per_run_hard_usd = 5

[repos."~/src/shop"]
goal = "Checkout must stay fast"
protected = ["main", "release/*"]

[[roles]]
id = "lead"
name = "Tech lead"
dispatch = true
review = true
push = "unprotected"      # none | unprotected | any
merge = true
spend_cap_usd = 20

[[agents]]
id = "ada"
name = "Ada"
role = "lead"
reports_to = "bob"        # id của thành viên khác
persona = "code-reviewer" # id persona đóng gói sẵn
kind = "claude"
model = "opus"

[[routines]]              # giai đoạn 6, xem "Routine theo lịch"
name = "nightly"
cron = "0 2 * * *"        # phút giờ ngày tháng thứ, giờ địa phương
enabled = true            # mặc định false
catch_up = "once"         # skip (mặc định) | once
action = "dispatch"       # dispatch (mặc định) | digest: chỉ hiện tóm tắt trong ngày, không mở hộp thoại
repo = "~/src/shop"       # đường dẫn hoặc remote; trống = workspace đang chọn
issue = "label:ready"     # "#123", "label:TÊN" hoặc từ trong tiêu đề
prompt = "Triage new issues"
member = "ada"            # agent, model, persona, host lấy từ thành viên
persona = "code-reviewer" # các khoá sau ghi đè thành viên
kind = "claude"
model = "opus"
host = "builder"          # ID hoặc nhãn host
mode = "auto"             # manual (mặc định) | auto: mục chưa đặt được chọn theo vai trò và việc
effort = "high"           # auto | low | medium | high | xhigh | max (chỉ Claude)
skills = ["loop"]         # auto | danh sách skill (chỉ Claude)
profile = "work"          # auto | tên profile claude-swap (chỉ Claude, máy này)

[guard]                   # giai đoạn 9, xem "Hoàn thiện"
pre_push = true           # mặc định false; [repos."<kho>".guard] ghi đè

[assistant]               # model phụ lọc/phân loại/tóm tắt cho model chính
enabled = false           # mặc định tắt: dữ liệu gửi tới nhà cung cấp model
model = "haiku"           # mặc định haiku

[autopilot]               # chính sách của autopilot có giám sát
max_concurrent = 2        # 0–32; chỉ đề xuất dispatch khi ít agent hơn
allow_merge = false       # đề xuất merge run đã Approved
merge_method = "squash"   # merge | squash | rebase
ready_labels = ["ready"]  # rỗng = không issue nào sẵn sàng
snooze_minutes = 60       # đề xuất bị từ chối vắng mặt bấy lâu (tối đa 10080)
```

`spend_cap_usd` của vai trò là mức một **thành viên** được tiêu trong kỳ ngân
sách của công ty (tổng chi phí các run mà thành viên đó làm, đọc từ ledger, cập
nhật mỗi 30 giây). Chạm mức này: autopilot ngừng đề xuất việc mới cho thành
viên đó (kể cả nhận review qua handoff); agent tự hành động với tư cách thành
viên bị từ chối; còn bạn dispatch cho thành viên đó thì chỉ nhận cảnh báo và
vẫn đi tiếp được, như với ngân sách cứng. Chi phí của task sửa lỗi do cổng
chất lượng gửi lại chưa tính vào hạn mức này khi đang gửi. Chi phí chưa biết
(chưa tổng hợp xong) thì không chặn gì.

Từ 80% hạn mức trở lên (chưa chạm), mọi dispatch cho thành viên đó, của bạn hay của
agent, vẫn đi tiếp nhưng ghi một dòng cảnh báo `budget_warn` vào dòng thời gian.


Chế độ của autopilot (`off`, `supervised` hoặc `auto`) **không** nằm trong tệp: nó ở
ledger, nên sửa tệp không bao giờ bật autopilot.

Mục tiêu của kho (hoặc của công ty, nếu kho không đặt) được thêm vào phần ngữ
cảnh của prompt dispatch. Công ty đang chọn lưu trong `company.json` ở thư mục
trạng thái; `ofa company use SLUG` ghi tệp này và app đang chạy tự theo.

**Ledger** — `ofa/ledger.sqlite3` (WAL, migration riêng):

| Bảng | Nội dung |
|---|---|
| `run_meta` | run, kho mã, công ty, thành viên, persona, routine, trạng thái duyệt, worktree và host SSH chạy agent (trống là máy này) |
| `timeline` | sự kiện theo run: dispatch, prompt, điểm khôi phục, ghi chú review, kết luận, merge, bị từ chối, cảnh báo/tạm dừng ngân sách, bật/tắt autopilot |
| `cost_samples` | token vào/ra/cache và chi phí ước tính theo run, model và host đọc được transcript |
| `scan_cursor` | vị trí đã quét của từng tệp transcript; tệp trên host từ xa có khoá `ssh:HOST:ĐƯỜNG_DẪN` |
| `routine_fires` | lịch sử chạy routine |
| `autopilot_state` | autopilot của từng công ty: chế độ (`off`/`supervised`), lý do dừng |
| `autopilot_proposals` | hàng chờ duyệt: trạng thái `pending`/`approved`/`rejected`/`expired`/`failed`, thời điểm tạo và quyết định, công ty, khoá chống trùng, đề xuất dạng JSON (tối đa 4 KiB), kết quả |

Trạng thái duyệt: `Running → NeedsReview → ChangesRequested ⇄ NeedsReview →
Approved → Merged`, chuyển trạng thái bằng hàm thuần `review::transition`.

**Run đã xong chỉ giữ tới hết kỳ ngân sách** (quyết định của người dùng
2026-12-30): run có trạng thái `Merged` vẫn được giữ khi ghi merge. Ledger xoá
dòng `run_meta`, mọi dòng `timeline` và `cost_samples` của run đó khi thời điểm
cập nhật, lần ghi timeline mới nhất và mẫu chi phí mới nhất của nó đều trước
lúc bắt đầu kỳ ngân sách cũ nhất còn mở (sớm nhất trong ba mốc: nửa đêm hôm nay,
thứ Hai tuần này, ngày 1 tháng này, theo giờ máy; `company/budget.rs`). Vì mọi
kỳ ngân sách công ty và hạn mức `spend_cap_usd` đều là ngày, tuần hoặc tháng,
chi tiêu trong kỳ đang chạy luôn còn đủ. Worker ledger xoá một lần khi app mở và
lại ở lần ghi đầu tiên sau khi một kỳ kết thúc; không có timer riêng. Merge
không ai duyệt trong OFA không đổi trạng thái duyệt, nên run đó vẫn được giữ.
Run của task (`task-<id>`) được giữ cùng task, vì ngân sách của cây task cộng chi
phí của nó. Hệ quả: lịch sử của run đã merge (timeline, chi phí theo run, số đã
merge theo thành viên) mất sau khi kỳ kết thúc, và `ofa cost` hay digest với
mốc cũ hơn không còn đếm nó. Không bao giờ chạy `VACUUM`; chỉ chạy
`PRAGMA incremental_vacuum` khi tệp đã ở chế độ `auto_vacuum = INCREMENTAL`. Cơ
sở dữ liệu của orchestrator (dùng chung với agent-launcher) không bị xoá theo:
run đã dừng hay lỗi vẫn cần cho Remove worktree, cho ngữ cảnh lần thử trước và
để autopilot không giao lại issue.

## Module

| Module | Vai trò |
|---|---|
| `company/` | model, nạp và kiểm tra, sửa TOML, cây tổ chức, công ty đang chọn |
| `policy/` | `Actor`, `Intent`, `authorize() -> Result<Grant, Denied>` |
| `ledger/` | store, migration, timeline, trạng thái duyệt, chi phí |
| `cost/` | quét `~/.claude/projects/**/*.jsonl` và `~/.codex/sessions` trên máy này và trên host SSH có run, gán cho run, bảng giá |
| `guard/` | pre-push hook tuỳ chọn cho worktree của run: sinh hook, cài/gỡ theo worktree, `ofa guard check-push` |
| `personas/` | ~12 persona lập trình đóng gói sẵn (từ agency-agents, MIT) |
| `routines/` | bộ phân tích cron 5 trường, bộ lập lịch theo timer GPUI |
| `autopilot/` | `plan()` thuần, hàng chờ duyệt, runner 30 giây, service orchestrator không cần view |

`policy::authorize` kiểm tra lần lượt: kho mã được phép → mức quyền của hành
động (`auto`/`confirm`/`deny`) → quyền của vai trò →
nhánh được bảo vệ → bước duyệt đã Approved (với merge) → số agent song song →
ngân sách cứng, giới hạn mỗi run (`per_run_hard_usd`: run đã tiêu từ mức đó trở
lên thì agent và autopilot bị từ chối hành động tốn token, người dùng vẫn tiếp
tục được kèm cảnh báo; số liệu cập nhật khoảng 30 giây một lần) và trần chi tiêu
của vai trò. Mỗi lần từ chối được ghi vào timeline.

## Giao diện

- **Thanh bên:** bộ chuyển công ty, chấm trạng thái autopilot.
- **Thanh trạng thái:** chip autopilot ("Autopilot off" hoặc "Autopilot
  supervised · N waiting", mở cửa sổ hàng chờ) với nút **Stop** dừng khẩn cấp
  (một chạm), chip ngân sách (vàng khi vượt mức mềm, đỏ khi vượt mức cứng).
- **Cửa sổ Autopilot:** hàng chờ duyệt của công ty đang chọn, kết quả và quyết
  định gần đây, nút Dừng khẩn cấp.
- **Tab "Công ty":** sơ đồ tổ chức, bảng run theo trạng thái duyệt, chi phí,
  routine, autopilot (bật bằng một hộp thoại xác nhận liệt kê các rào chắn).
- **Orchestrator:** timeline, thanh duyệt, chi phí cho từng run; hộp thoại
  dispatch có chọn persona, thành viên và ngữ cảnh.
- **Fan-out:** chọn persona cho từng lane.
- **Cài đặt › Công ty:** danh sách công ty (bấm vào một dòng để sửa công ty đó;
  chỉ dòng đang chọn có Đổi tên, Mở TOML, Xoá) và nút **+ Tạo công ty**. Cài
  đặt của công ty đang chọn chia thành tab:
  - **Tổng quan** (mở đầu tiên): **sơ đồ hoạt động** — sơ đồ tổ chức, mỗi
    thành viên là một thẻ màu theo việc đang làm: Cần bạn (agent chờ bạn trả
    lời), Đang làm việc, Cần sửa, Chờ duyệt, Chờ merge, Đang mở (có lượt chạy
    nhưng agent đang nghỉ), Rảnh; kèm nhánh đang làm, số lượt chạy và chú thích
    đếm từng trạng thái. Lượt chạy chưa merge của 7 ngày gần nhất (ledger,
    `run_meta.member_id`) được khớp theo nhánh với workspace của daemon để biết
    agent đang làm gì; đọc lại mỗi 30 giây khi tab đang mở. Mỗi thẻ còn ghi
    lượt chạy hiện tại bắt đầu bao lâu rồi (lần ghi đầu tiên vào timeline), chi
    tiêu hôm nay và số lượt chạy đã merge từ thứ Hai tuần này. Bấm vào thẻ để mở
    workspace có nhánh của lượt chạy đó (ở cửa sổ có daemon hiện nó), hoặc mở
    orchestrator — nơi liệt kê lượt chạy và timeline — khi chưa workspace nào
    hiện nhánh đó. Thành viên Rảnh của công ty đang dùng có nút **Giao việc**:
    orchestrator của kho mã công ty (hoặc workspace đang mở) hiện banner, bạn
    chọn một mục, hộp thoại giao việc mở sẵn agent, model, persona và host của
    thành viên, và lượt chạy được ghi `member_id` của họ. Bạn vẫn phải xác nhận
    hộp thoại. Tiếp theo là các
    thẻ Autopilot (chế độ, số đề xuất chờ
    duyệt, nút Mở hàng chờ và Dừng khẩn cấp), Chi tiêu (chi tiêu kỳ này so với
    ngân sách, thanh tiến độ), Hôm nay (digest từ ledger: chi tiêu, hoạt động,
    thành viên tốn nhất), Đội ngũ và Kho mã. Đây là phần trong app của
    `ofa autopilot status`, `ofa budget`, `ofa digest`, `ofa org`.
  - **Tiến độ** (workflow): bảng chia cột theo giai đoạn, mỗi cột một màu:
    Đang làm việc, Cần bạn, Đang mở, Cần sửa, Chờ duyệt, Chờ merge, Xong tuần
    này. Mỗi lượt chạy là một thẻ: avatar màu riêng của thành viên, tên, nhánh,
    bắt đầu bao lâu rồi và thanh tiến độ 5 bước (Đã giao → Đang làm → Chờ duyệt
    → Đã duyệt → Đã merge). Dòng đầu đếm việc đang chạy, số cần bạn và số xong
    tuần này; người rảnh hiện thành chip có nút **Giao việc** (công ty đang
    dùng). Bấm một thẻ để mở chi tiết dưới bảng: các bước đã qua, chi tiêu hôm
    nay, timeline của lượt chạy (đọc từ ledger ở nền, mới nhất trước) và nút
    **Mở workspace**; bấm lại thẻ hoặc **Đóng** để ẩn. Dữ liệu lấy cùng lần đọc
    với Tổng quan (lượt chạy mở trong 7 ngày, lượt merge từ thứ Hai).
  - **Cơ bản:** tên, mục tiêu, tài khoản GitHub, kho mã (nhánh bảo vệ, team
    Linear).
  - **Đội ngũ:** vai trò, thành viên, sơ đồ tổ chức. Thành viên có persona
    hiện mô tả persona và nút **Xem vai trò** (nội dung `ofa persona show`).
  - **Tự động** và **Quy tắc** chỉ hiện khi bật **Hiện cài đặt nâng cao**:
    autopilot (chế độ, nhãn sẵn sàng, số agent cùng lúc, đề xuất merge, cách
    merge, thời gian tạm hoãn), **model phụ** (`[assistant]`: bật/tắt, model),
    routine, handoff; **duyệt trước khi merge** (`review_gate`), ngân sách,
    cổng chất lượng, ma trận quyền.
- **Tạo công ty** là bảng hai bước thay chỗ trang cho đến khi xong: (1) bắt đầu
  từ một đội có sẵn (thẻ mẫu), mô tả để Claude soạn, hoặc trống; (2) nhập tên
  hay mô tả rồi **Tạo**. Công ty mới được chọn và mở ở tab Cơ bản; Esc huỷ.
- **Khi cần bạn:** khi một thành viên của công ty đang dùng chuyển sang Cần
  bạn (agent trên nhánh của lượt chạy chờ bạn trả lời), nút chuyển công ty trên
  sidebar hiện chấm đỏ đếm số người đang chờ, và app gửi một thông báo desktop
  "Ada cần bạn" (tên công ty · nhánh) — trừ khi thông báo đang tắt trong Cài
  đặt. Bấm thông báo để mở workspace đó. Người đã chờ sẵn lúc mở app hay đổi
  công ty chỉ được đếm, không báo lại. Vòng kiểm tra chạy nền: đọc lượt chạy
  từ ledger mỗi 30 giây và so với agent mỗi 3 giây. Thông báo này có thêm
  tên thành viên và công ty; Herdr vẫn có thể gửi thông báo "Needs attention"
  của riêng nó cho cùng pane.
- Routine có `member` giờ cũng ghi `member_id` của thành viên đó vào lượt chạy.

## Dòng lệnh

`company`, `org`, `persona`, `cost`, `budget`, `timeline RUN`,
`review verdict approve|changes --run ID`, `task dispatch ITEM --member NAME`,
`routine`, `autopilot [status]|queue|stop`, `guard [status]|check-push`.
Mọi lệnh có `--json` và
`--window`. `autopilot status` và `queue` đọc tệp công ty và ledger ngay tại
chỗ; `autopilot stop` qua socket điều khiển, chạy ngay. Không có lệnh duyệt
hay bật autopilot: duyệt chỉ trong app, chế độ đặt trong Cài đặt › Công ty.

## Routine theo lịch

`routines/` gồm bộ phân tích cron 5 trường tự viết (`*`, danh sách, khoảng,
bước, tên `JAN`/`MON`, Chủ nhật là 0 hoặc 7, và `@hourly`, `@daily`,
`@weekly`, `@monthly`, `@yearly`) và bộ lập lịch là một timer GPUI cấp app.
Như Vixie cron, khi cả ngày trong tháng lẫn thứ đều bị giới hạn thì ngày khớp
một trong hai. Giờ là giờ địa phương và an toàn với DST: phút bị nhảy qua khi
sang giờ mùa hè không chạy, phút lặp lại khi lùi giờ chỉ chạy một lần (lần
đầu). Việc tìm lần chạy kế tiếp có giới hạn (tám năm).

- Timer ngủ tới routine bật kế tiếp của công ty đang chọn (tối đa một phút,
  để thấy chỉnh sửa và việc đổi công ty). Khi tới giờ, app ghi `routine_fires`
  trên background executor, khoá theo phút đã lên lịch trong một giao dịch
  `IMMEDIATE`, nên một phút không bao giờ chạy hai lần, kể cả sau khi khởi
  động lại hay khi có hai tiến trình. Không có ledger thì không có routine.
- Giai đoạn này chưa có autopilot, nên routine tới giờ chỉ hiện một thẻ
  "Routine X is due" trong cửa sổ chính; nút **Open dispatch** mở orchestrator
  của kho mã routine chỉ tới, rồi mở hộp thoại dispatch trên issue khớp
  `issue` với agent, model, persona, chỉ dẫn và host điền sẵn. Không có issue
  khớp (hoặc routine không đặt `issue`) thì một dải thông báo nhờ bạn chọn
  mục; hộp thoại của mục đó được điền sẵn. Người dùng luôn xác nhận.
- `action = "digest"` biến routine thành báo cáo: tới giờ, app đọc ledger (cùng dữ
  liệu với `ofa digest`: chi tiêu từng thành viên, số mục timeline theo loại, số đề
  xuất đang chờ, tính từ nửa đêm của ngày đó) và hiện thẻ "Digest X" trong cửa sổ
  chính, không có nút dispatch; trang điện thoại hiện bản mới nhất ở Tổng quan. Nó
  không dispatch gì; `routine run` với routine như vậy bị từ chối. Routine vẫn phải
  `enabled = true`.
- Lần chạy bị lỡ khi app đóng được bỏ qua. `catch_up = "once"` cho routine
  chạy một lần khi mở app, ở phút bị lỡ gần nhất, nếu phút đó sau lần chạy
  theo lịch cuối cùng đã ghi; routine chưa từng chạy thì không bù.
- Run đã dispatch từ routine mang tên routine trong `run_meta.routine` và
  trong payload của mục `dispatched` trên timeline.
- `routine_fires.outcome` là `due`, `caught_up` hoặc `manual` (Run now trong
  Cài đặt › Công ty, hay `ofa routine run NAME`).
- Cài đặt › Công ty có mục Routine: thêm, sửa, xoá, bật/tắt, lịch được kiểm
  tra khi lưu và có xem trước lần chạy kế tiếp, cùng nút **Run now**.
- Dòng lệnh: `routine [list]` đọc tệp công ty và `routine_fires` ngay tại chỗ;
  `routine run NAME` qua socket điều khiển chỉ mở hộp thoại đã điền sẵn.

## Chế độ tự chạy 24/7 (autopilot)

- Chạy khi app đang mở; agent sống trong daemon Herdr.
- Tắt mặc định, bật riêng từng công ty, cần **một lần xác nhận** khi bật; sau đó
  không hỏi từng hành động.
- Tự chọn issue sẵn sàng (đang mở, không bị chặn, có nhãn sẵn sàng, thuộc kho
  được phép, chưa có run), giao theo vai trò, gửi review cho agent reviewer,
  merge chỉ khi chính sách công ty cho phép và run đã Approved.
- Rào chắn: số agent song song tối đa, ngân sách cứng (vượt thì tạm dừng
  autopilot, không dispatch mới), danh sách kho được phép, nhánh được bảo vệ,
  nút dừng khẩn cấp, nhật ký đầy đủ.
- **Hai chế độ bật được: `supervised` và `auto`.** Ở `supervised`, autopilot chỉ
  lập kế hoạch và đề xuất; mỗi dispatch, prompt, task sửa lỗi, merge, push hay PR
  nó đề xuất vào hàng chờ duyệt và chỉ chạy sau khi bạn duyệt trong app (từng mục
  hoặc "Approve selected"), với tư cách `Actor::User` qua `policy::authorize`.
  - *Chế độ `auto`* (`autopilot/auto.rs`): sau mỗi lần lập kế hoạch, đề xuất nào
    có **mọi hành động ở mức `auto`** trong ma trận quyền (của kho nếu có, không
    thì của công ty) được tự duyệt và chạy theo đúng đường duyệt bên dưới, nên vai
    trò, ngân sách, nhánh được bảo vệ, cổng review và `max_concurrent` vẫn chặn.
    Hành động ở `confirm` hoặc `deny` (mặc định của `merge`) vẫn nằm trong hàng
    chờ; routine đến giờ luôn chờ vì nó chỉ mở hộp thoại để bạn xác nhận. Nút dừng
    khẩn cấp và vượt ngân sách cứng dừng cả hai chế độ.
  - *Đồng bộ không cần view:* khi chế độ khác `off`, app chạy `Service` của
    orchestrator cho các kho mà công ty đang chọn ghi bằng đường dẫn (tối đa 8;
    kho chỉ ghi bằng remote không có checkout để đồng bộ), dừng ngay khi tắt
    hoặc đổi công ty. Đăng nhập GitHub, workspace và trạng thái agent lấy từ
    cửa sổ chính phía trước.
  - *Lập kế hoạch* (`autopilot/plan.rs`, hàm thuần) mỗi 30 giây: issue sẵn
    sàng (đang mở, không bị chặn, có một nhãn trong `ready_labels`, thuộc kho
    được phép, chưa có run) được giao cho thành viên có quyền dispatch (thành
    viên có persona trùng một nhãn, dạng `frontend-developer` hoặc
    `persona:frontend-developer`, được ưu tiên; còn lại lần lượt), trong số
    chỗ `max_concurrent` trừ số agent đang làm; run do OFA dispatch mà
    agent đã xong được đề xuất chạy cổng (nếu bật) rồi đánh dấu sẵn sàng
    review; run Approved được đề xuất merge khi `allow_merge`; routine đến giờ
    được đề xuất mở hộp thoại dispatch. Mỗi đề xuất có lý do đọc được. Đề xuất
    đang chờ không bị xếp lại; đề xuất đã từ chối, duyệt hoặc thất bại vắng
    mặt `snooze_minutes`; đề xuất không còn đúng thì hết hạn.
  - *Duyệt:* chuyển đề xuất từ `pending` sang `approved` trong ledger (chỉ một
    quyết định thắng), rồi lấy `Grant` cho người dùng và gọi `perform`
    (dispatch qua service không cần view), ghi verdict "ready" vào ledger,
    chạy cổng trong view orchestrator đang mở kho đó (chưa mở thì báo lỗi),
    hoặc merge qua `pr_actions` (tra cứu PR, kiểm tra đầu nhánh vẫn là nhánh
    của run). Lỗi được hiện trong cửa sổ và ghi vào đề xuất (`failed`) cùng
    timeline của autopilot.
  - *Ngân sách:* vượt ngân sách cứng thì ngừng đề xuất dispatch và routine
    mới (ghi `budget_pause` một lần), vẫn đề xuất review/merge việc đã làm.
  - *Dừng khẩn cấp* (cửa sổ, chip, `ofa autopilot stop`): tắt chế độ
    của mọi công ty ngay, dừng đồng bộ, cho các đề xuất đang chờ hết hạn. Merge
    đã gửi tới GitHub vẫn hoàn tất ở đó.
  - Timeline của autopilot (bật/tắt, tóm tắt mỗi lần kế hoạch đổi, tạm dừng
    ngân sách, quyết định) nằm trong ledger dưới run `autopilot:<slug>`.
- **Giới hạn cần biết:** agent tự `git push` từ shell của nó nên app không chặn
  tuyệt đối được. Giảm thiểu bằng chính sách trong prompt, pre-push hook tuỳ chọn
  theo từng worktree (xem "Hoàn thiện"; `git push --no-verify` bỏ qua được
  hook), và branch protection của GitHub. Danh tính agent dựa trên
  biến môi trường của ô nên vai trò chống được nhầm lẫn của agent, không chống
  được kẻ tấn công cùng tài khoản máy.

## Chuyển giao giữa các thành viên (handoff)

Kiểu "đội" của openrig: một thành viên làm xong thì thành viên khác nhận phần
tiếp theo. Khai báo cạnh trong file công ty:

```toml
[[handoffs]]
from = "ada"   # người build
to = "bob"     # người review (vai trò phải có quyền dispatch)
```

Khi run của OFA do `from` làm xong (agent rảnh, và các cổng chất lượng đã qua
nếu có bật), autopilot **đề xuất** một bước "Chuyển sang review": khởi động
agent của `to` trong một worktree mới tách từ nhánh của run, với lời nhắc đọc
diff so với nhánh gốc, chạy test nếu nhanh, báo cái đúng, cái sai và thay đổi
nên yêu cầu, **không viết lại hay commit**. Tiêu đề và mô tả issue được bọc như
dữ liệu không đáng tin. Bước này là một `dispatch` nên đi qua `policy::authorize`,
ma trận quyền, ngân sách cứng và hạn mức chạy song song như mọi dispatch; ở chế
độ có giám sát nó nằm trong hàng đợi chờ bạn duyệt. Mỗi cạnh chỉ đề xuất một
lần cho mỗi run, và không đề xuất nếu `to` đã có run trên cùng issue. Một
đội khởi chạy cùng lúc nhiều thành viên trên một issue đã có sẵn ở fan-out.
Cạnh có thể thêm hoặc xoá trong Cài đặt › Công ty › Handoffs; xoá một thành viên
cũng xoá các cạnh của họ.

## Cổng chất lượng cho task phần mềm

Với công ty/dự án phát triển phần mềm, mỗi run có thể bật ba cổng chạy sau khi
agent báo xong: lệnh kiểm tra của chính kho (`checks`), e2e và review code. Hai cổng sau chỉ **gọi CLI bên ngoài** (cài trên máy chủ chạy agent),
không nhúng runtime vào app; app đọc báo cáo JSON trên worker thread và ghi kết
quả vào timeline. Hành động của cổng đi qua ma trận quyền (`run_checks`,
`run_e2e`, `run_code_review`, `create_fix_task`).

### Cổng checks — lệnh kiểm tra của chính kho

Chạy `command` (qua `sh -c`, hoặc `cmd /C` trên Windows) trong worktree của run,
giới hạn 20 phút và 256 KiB đầu ra mỗi luồng, với môi trường tối thiểu (không
truyền biến nào của bạn). Thoát `0` là đạt. Mã khác `0` là trượt: phần cuối đầu
ra được trích, làm sạch và bọc như dữ liệu không đáng tin trong task sửa lỗi gửi
lại cho agent của run, kèm lời dặn không sửa lệnh, không bỏ hay xoá test. Mã 126
hoặc 127 (không chạy được lệnh) là lỗi môi trường: cổng dừng và báo bạn, không
nhờ agent sửa. Cổng không tốn token nên không tính vào ngân sách.

### Cổng e2e — [tester-army/e2e](https://github.com/tester-army/e2e) (Apache-2.0)

1. **Sinh test:** gửi cho agent của run một prompt tiếp theo trong worktree của
   nó: viết test `*.e2e.ts` cho nội dung task, theo skill `.claude/skills/e2e`.
   Lần đầu cho mỗi kho: `npx e2e init --yes --skills .claude/skills --no-install`
   và `npm i -D e2e @e2e-dev/web ai` (ghim phiên bản vì e2e chưa tới 1.0).
2. **Chạy:** tiến trình nền có giới hạn đầu ra:
   `E2E_TELEMETRY_DISABLED=1 CI=1 APP_URL=<url> npx e2e run --reporter junit
   --output .e2e/gate-<lần> --max-failures 5 --max-duration 900000`.
3. **Đánh giá:** mã thoát 0 và `run.summary.failed == 0` trong `report.json`
   (`schemaVersion: report-1`) là **đạt**. Mã 1 là test lỗi → tạo task sửa lỗi
   kèm tên test, thông báo lỗi và đường dẫn `trace.md`, giao cho agent. Mã 2/3/4
   là lỗi môi trường (cấu hình, khóa API, nhà cung cấp model) → dừng cổng và báo
   bạn, **không** tạo task sửa để tránh vòng lặp vô ích.
4. **Lặp:** chạy lại tới khi đạt, tối đa N vòng (mặc định 3) và trong ngân sách.
   Bộ test được giữ cố định sau vòng đầu để agent sửa code chứ không sửa test cho
   qua. Kết quả "flaky" được coi là đạt nhưng ghi lại.

Cấu hình theo kho: URL ứng dụng cần test (hoặc lệnh khởi động + `readyUrl`),
nhà cung cấp model cho e2e (OpenRouter, OpenAI, Vercel AI Gateway hoặc endpoint
tương thích OpenAI), số vòng tối đa.

Bảng `[gates]` của công ty là mặc định, `[repos."<kho>".gates]` ghi đè từng
khoá nó đặt. `checks`, `e2e` và `code_review` là công tắc hoặc bảng có `enabled` (TOML
không cho một khoá vừa là giá trị vừa là bảng). Biến môi trường chỉ ghi
**tên**; giá trị lấy từ môi trường của bạn và chỉ truyền cho tiến trình con:

```toml
[gates]
max_rounds = 3            # 1–10
severity = "high"         # info | low | medium | high | critical
code_review = true

[gates.checks]
enabled = true
command = "cargo fmt --check && cargo test"   # shell chạy trong worktree

[gates.e2e]
enabled = true
app_url = "http://localhost:3000"
start_command = "npm run dev"   # tuỳ chọn, chạy trong worktree, dừng sau test
ready_url = "http://localhost:3000/health"
env = ["OPENROUTER_API_KEY"]
pinned_version = "0.4.2"

[gates.code_review]
enabled = true
mode = "api"              # api | delegate (delegate chưa hỗ trợ)
env = ["OPENAI_API_KEY"]
```

Trạng thái hiện tại: cổng tự chạy khi agent của một run (do OFA
dispatch, trên máy này) chuyển từ đang làm sang rảnh lần đầu, hoặc khi bấm
**Run gates** trên thanh cổng của tab Agent; checks chạy trước, rồi e2e, rồi review.
Cổng chạy trên host từ xa **chưa được hỗ trợ**: run trên host khác bị từ
chối với lỗi "not supported yet" (xem "Hoàn thiện"). Chế độ `delegate`, `ocr session compare` (hiện chỉ
so số nhận xét giữa các vòng) và ghi token của cổng vào `cost_samples` còn để
sau. `ofa gate status --run ID` đọc trạng thái từ ledger;
`ofa gate run checks|e2e|review --run ID` chạy qua app.

### Cổng review code — [alibaba/open-code-review](https://github.com/alibaba/open-code-review) (Apache-2.0)

1. **Chạy:** `ocr review --repo <worktree> --from <base> --to <nhánh của run>
   --format json --audience agent --output <ledger>/ocr-<lần>.json
   --max-tokens-budget 400000 --timeout 15`.
2. **Đánh giá:** mã thoát 0, `status` khác `completed_with_errors`, và không có
   nhận xét nào từ mức nghiêm trọng đã đặt trở lên (mặc định `high`) là **đạt**;
   `skipped` cũng là đạt. Mã thoát khác 0 hoặc tệp không đọc được là **lỗi cổng**,
   không phải đạt.
3. **Không đạt:** gom nhận xét theo tệp thành một task sửa cho agent của run
   (qua đường ghi chú review sẵn có), agent commit, rồi review lại. Dừng khi
   `ocr session compare` không còn nhận xét `new` hay `persisting` từ ngưỡng trở
   lên, hoặc sau tối đa 3 vòng.
4. **Chỉ có gói đăng ký, không có khóa API:** dùng chế độ `ocr delegate`, một
   agent reviewer tự review và phải ghi đúng schema JSON để app kiểm tra.

### An toàn chung

- Kết quả test và nhận xét review là **văn bản không tin cậy** đi vào prompt:
  giới hạn kích thước (8 KiB mỗi mục, 32 KiB tổng), bỏ ký tự điều khiển, bỏ
  trường `thinking`, bọc thành dữ liệu trích dẫn; không bao giờ tự chạy
  `suggestion_code`.
- Khóa API chỉ truyền qua biến môi trường của tiến trình con, không đưa vào
  prompt, TOML hay log. `.e2e/` nằm trong `.gitignore`.
- Mỗi vòng tốn tiền gọi model: có giới hạn vòng, `--max-tokens-budget`, cache
  replay của e2e, và số token được ghi vào `cost_samples` để tính ngân sách.

## Hoàn thiện (giai đoạn 9)

### Chi phí trên máy từ xa

- Run dispatch tới host SSH (kể cả "chạy ở host khác" của dispatch) ghi
  `run_meta.host` (đích SSH) và `run_meta.worktree` (đường dẫn worktree trên
  host đó), qua migration 3 → 4. Worktree cục bộ có `host` trống; việc gán chi
  phí cục bộ chỉ xét worktree có `host` trống, nên đường dẫn trùng nhau giữa
  hai máy không bao giờ gán nhầm.
- Worker chi phí (`cost/remote.rs`, cùng luồng nền với quét cục bộ, không bao
  giờ trên UI thread) mỗi lượt hỏi tối đa 4 host có run hoạt động trong 3
  ngày qua, xoay vòng giữa các host. Mỗi host hai script qua cơ chế host
  script của Teleport: một lần liệt kê transcript sửa trong 3 ngày (tối đa
  2000 tệp, mới nhất trước, `stat` dạng GNU rồi BSD), rồi một lần đọc phần
  tăng thêm của các tệp đã đổi từ con trỏ (tối đa 32 tệp, 1 MiB mỗi tệp,
  4 MiB mỗi host). Mỗi script có giới hạn đầu ra và hạn chót 45 giây; host
  lỗi được ghi log và thử lại lượt sau.
- Byte đọc về được phân tích đúng như transcript cục bộ (`cost/scan`), con
  trỏ lưu trong `scan_cursor` với khoá `ssh:HOST:ĐƯỜNG_DẪN`, mẫu chi phí mang
  `host`, và được gán cho run theo tiền tố worktree trên chính host đó.
- Chi phí từ xa hiện như chi phí cục bộ: chip chi phí của run (kèm nhãn
  "remote HOST"), ngân sách công ty, `ofa cost` (thêm cột host: `local` hoặc
  đích SSH). Dòng "this machine" của bảng Usage vẫn chỉ tính máy này; khi cửa
  sổ đang xem một host SSH, bảng hiện "Spend (est., remote HOST)".
- Chưa làm: host WSL (Teleport không chạy host script vào WSL, và orchestrator
  không dispatch tới WSL).

### Cổng chất lượng trên host từ xa

Chưa hỗ trợ. Chạy e2e trên host từ xa cần khởi động ứng dụng ở đó, chờ
`ready_url` từ phía host, chuyển biến môi trường chứa khoá API qua SSH và lấy
báo cáo về; phần đó lớn hơn phạm vi giai đoạn này. Run trên host khác bị từ
chối rõ ràng: "Quality gates on another host are not supported yet".

### Pre-push hook tuỳ chọn

- Bật bằng `[guard] pre_push = true` trong tệp công ty, hoặc
  `[repos."<kho>".guard]` cho từng kho (kho ghi đè công ty; mặc định tắt).
  Cài đặt › Công ty có công tắc "Pre-push guard" theo cùng phạm vi với mục
  cổng chất lượng.
- Mỗi worktree của run do OFA dispatch **trên máy này** nhận hook ngay khi
  dispatch xong (trên luồng của dispatch), và một luồng nền (`herdr-guard`,
  mỗi phút, tối đa 64 worktree mới nhất) giữ hook khớp với tệp công ty: cài
  khi bật, viết lại khi nhánh bảo vệ hay vai trò đổi, gỡ khi tắt.
- Cách cài: `git config --local extensions.worktreeConfig true` (cấu hình
  chung của kho phải bật mở rộng này để Git đọc cấu hình riêng của worktree)
  rồi `git config --worktree core.hooksPath <git-dir của worktree>/ofa-guard`.
  Không bao giờ ghi vào `.git/hooks` dùng chung; worktree chính không được
  cài; `core.hooksPath` người dùng đã đặt ở bất kỳ phạm vi nào được giữ
  nguyên, và việc cài bị từ chối, ghi log và hiện trong `ofa guard status`
  (`foreign`). Kho đặt `core.bare = true` hay `core.worktree` trong cấu hình
  chung cũng bị từ chối. Hook trong `.git/hooks` của kho vẫn chạy qua stub
  chuyển tiếp, và `pre-push` của kho chạy sau khi hook của OFA cho qua.
- Thư mục `ofa-guard` gồm `pre-push` (mang dấu `# ofa-managed-hook`),
  `guard.json` (run, kho, công ty, thành viên, cùng ảnh chụp nhánh bảo vệ và
  phạm vi push) và `protected` (mẫu `case` của POSIX sh sinh từ glob). Chỉ tệp
  mang dấu mới bị viết lại hay xoá. Git xoá thư mục cùng worktree; tắt cài
  đặt thì luồng nền gỡ `core.hooksPath` (chỉ khi nó trỏ tới thư mục này) và
  thư mục. `extensions.worktreeConfig` được để lại.
- Quyết định: hook gọi `ofa guard check-push` (đường dẫn tuyệt đối của tệp
  thực thi lúc cài) với các dòng ref trên stdin. Lệnh này đánh giá
  `Intent::PushBranch` qua `policy::authorize_push` với tệp công ty hiện tại,
  với tư cách thành viên của run: vai trò `push = "none"` không push được
  nhánh nào, `unprotected` không push được nhánh bảo vệ, chỉ `any` push được
  nhánh bảo vệ; run không có thành viên không push được nhánh bảo vệ; mức
  `push_branch = "deny"` của ma trận chặn mọi push (hook không có hộp thoại
  nên `confirm` không chặn). Mỗi lần từ chối ghi mục `denied` vào timeline của
  run (ghi thẳng vào ledger, không cần app chạy). Đọc tệp công ty lỗi thì
  dùng ảnh chụp trong `guard.json`.
- Không có tệp thực thi `ofa`, hook tự quyết bằng `protected` với cùng ngữ
  nghĩa glob như `policy/glob.rs`: mẫu chỉ có wildcard đơn kèm số `/` phải
  khớp nên khớp đúng như policy; `**/` được mở thành hai mẫu; glob trộn `**`
  với wildcard đơn khớp rộng hơn (từ chối nhiều hơn, không bao giờ ít hơn);
  glob chứa ký tự Git cấm trong tên nhánh không khớp nhánh nào. Trường hợp
  này không ghi timeline, chỉ in ra lỗi của hook.
- **Hook chỉ là rào mềm:** agent có thể bỏ qua bằng `git push --no-verify`
  hay tự đổi cấu hình Git. Vẫn nên bật branch protection của GitHub.
- Chưa làm: hook cho worktree trên host từ xa.

## Điều phối bằng agent giám sát (`ofa task`)

Khác với autopilot và handoff (OFA chọn việc), ở đây **một agent giám sát** tự
lập kế hoạch rồi giao từng bước (plan, design, code, review) cho agent con, bất
kỳ nhà cung cấp nào Herdr chạy được (Claude, Codex, Gemini, ...). OFA chỉ lưu cây
task, giữ hạn mức và đánh thức agent cha khi con xong. Lệnh đầy đủ nằm ở
[docs/cli.md](cli.md#agent-tasks); kế hoạch gốc ở
`docs/plans/2026-12-21-agent-dispatch-hub.md`.

### Bắt đầu

```sh
ofa task start "Thêm xuất CSV cho trang báo cáo" --repo . --kind claude --model opus
```

Lệnh luôn mở hộp thoại của app, trong orchestrator của workspace đang gõ lệnh
(hoặc của workspace đang mở repo mà `--repo` chỉ tới), cũng như form task mới
trên điện thoại: hộp thoại hiện mục tiêu, agent giám sát (vai trò `plan` khi
không có `--kind`), bảng vai trò và **mọi hạn mức**; `--limit KEY=VALUE` điền
sẵn hạn mức. Hộp thoại không có mức effort, nên `--effort` bị từ chối. Bạn bấm xác
nhận một lần, và đó là sự đồng ý cho mọi agent con nằm trong các hạn mức đó. Sau
đó OFA tạo task gốc, mở worktree riêng và khởi động agent giám sát với lời nhắc
gồm mục tiêu, hạn mức, bảng vai trò và các lệnh `ofa task`.

### Hạn mức và vai trò

Mỗi task gốc có hạn mức, mặc định lấy từ `[tasks]` trong `config-gpui.toml`
(xem `crates/ofa/config-gpui.example.toml`) và chỉnh được trong hộp thoại:

| Hạn mức | Mặc định | Ý nghĩa |
|---|---|---|
| `max_running` | 3 | Số agent con chạy cùng lúc của một task gốc |
| `max_total` | 12 | Tổng số agent con ở mọi độ sâu |
| `max_depth` | 2 | Độ sâu lồng nhau tối đa dưới agent giám sát |
| `allowed_kinds` | các loại mà bảng vai trò nêu | Loại agent được chạy không cần duyệt |
| `allowed_profiles` | trống (mọi profile đang bật) | Profile claude-swap agent con Claude được dùng không cần duyệt ([Profile trong cây task](#profile-trong-cây-task)) |

Bảng vai trò `[tasks.roles]` ánh xạ vai trò sang `kind` hoặc `kind:model`; mặc
định `plan = claude:opus`, `design = codex`, `code = claude:sonnet`,
`review = claude:opus`. Mỗi mục chỉ thay vai trò cùng tên. `--kind`, `--model` và
`--effort` của `ofa task spawn` ghi đè vai trò.

### Giao việc

Trong pane của mình, agent giám sát chạy:

```sh
ofa task spawn --role design "Thiết kế nút và hộp thoại xuất; commit docs/design/csv-export.md"
ofa task spawn --role code --after 2 "Cài xuất CSV theo docs/design/csv-export.md"
```

Mỗi lệnh in JSON có `id`, `state`, `branch`, `pane`: **lấy id từ JSON, không đoán**.
Mỗi agent con có worktree và nhánh riêng, tách từ HEAD nhánh của agent đã giao;
`--after ID` giữ task ở `queued` đến khi task ID báo cáo, rồi tách từ nhánh của ID.
Khi người dùng đã tạm dừng cây, task mới ở `queued` với lý do `paused` và khởi
động sau khi tiếp tục.
Chỉ phần đã commit được mang theo. Agent giám sát tự merge phần giữ lại; OFA không
tự merge.

Chỉ pane của một task đang `running` mới gọi được `spawn` và `report`, và OFA
kiểm tra hạn mức trong cùng một giao dịch với việc ghi task, nên hai lệnh song
song không thể cùng lấy suất cuối cùng.

### Báo cáo

Khi xong, agent con chạy:

```sh
ofa task report --status done "Thiết kế ở docs/design/csv-export.md, nhánh ofa/t2-design; còn 2 câu hỏi: ..."
```

Báo cáo dài tối đa 16 KiB. `done` bị từ chối khi worktree còn thay đổi chưa
commit (trừ khi `--allow-dirty`) hoặc khi còn task con chưa xong (trừ khi
`--cancel-children`); `failed` luôn đi qua và huỷ cả cây con còn mở. Agent cha
được báo bằng **một dòng cố định** gõ vào pane của nó, chỉ có id và trạng thái:

```
[ofa task 2 design done] Read the report with: ofa task show 2
```

Với task do người dùng chạy lại, dòng ghi thêm task gốc:
`[ofa task 7 code done, re-run of 3] Read the report with: ofa task show 7`.

Nội dung báo cáo không bao giờ được gõ vào, vì đó là văn bản không đáng tin của
agent khác; agent cha đọc bằng `ofa task show 2`, lệnh in từng dòng báo cáo sau
`| ` như dữ liệu. Mỗi task con kết thúc được báo một lần, chỉ khi agent cha đang
Idle hoặc Done (OFA thoát giữa lúc gõ và lúc ghi nhận thì có thể gõ lại). Agent
cha đang chờ ở `ofa task wait --any` (hoặc `wait ID`) nhận các task con đã xong
ngay trong đầu ra của lệnh, kèm `id`, `state`, `reason`, `report_status`, và dòng
gõ của chúng bị bỏ qua; hết giờ mà chưa con nào xong thì lệnh thoát mã 4. Agent con Idle/Done mà không báo
cáo thì sau 60 giây thành `finished_unreported` và cũng đánh thức cha, nên agent
giám sát không chờ mãi. Khi task gốc báo `done`, bạn nhận thông báo trên máy
tính và điện thoại.

### Phê duyệt

Yêu cầu vượt hạn mức (loại agent ngoài `allowed_kinds`, profile ngoài
`allowed_profiles`, quá `max_running`, `max_depth`) không bị từ chối: task vào `awaiting_approval`, và lệnh in
`reason`. Chỉ bạn quyết định, trong màn hình Tasks của orchestrator hoặc trên
điện thoại: duyệt thì agent khởi động, từ chối thì task thành `denied` và agent
cha được đánh thức. Duyệt nới `max_running`, `max_depth` và loại agent cho đúng
task đó; `max_total` vẫn giữ, nên khi đã hết suất, yêu cầu ở lại chờ với lý do
`max_total`. Không có lệnh `ofa` nào duyệt hay từ chối.

### Huỷ

Bạn huỷ task (cùng các task con còn mở, dừng agent của chúng) trong màn hình
Tasks của orchestrator, sau một hộp xác nhận, hoặc trên điện thoại.
`ofa task cancel ID` mở hộp xác nhận huỷ task ID ở màn hình Tasks của
orchestrator thuộc workspace của bạn; không có gì bị huỷ cho tới khi người dùng
xác nhận ở đó (id không có thoát mã 5, task đã kết thúc thoát mã 1). Worktree có
công việc được giữ lại; một lần khởi chạy còn dở thì xoá worktree mới nó vừa tạo,
vốn chưa có công việc nào. Agent giám sát bỏ
các task con còn mở bằng `ofa task report --cancel-children`; `failed` luôn huỷ
chúng. Task `queued` mà task `--after` của nó kết thúc `failed`, `cancelled`,
`denied` hoặc `finished_unreported` tự thành `cancelled` với lý do
`dependency_failed`. Nếu pane của agent giám sát đã mất, thông báo vẫn chờ trong
ledger (`ofa task list --json` cho thấy `notice_delivered: false`), và app hiện
"supervisor gone" kèm nút huỷ.

### Tab Tasks

Mỗi workspace có một tab **Tasks** riêng, liệt kê mọi task gốc; dải phía trên
dùng để chuyển giữa các cây. Mở lại thì tab cũ được đưa ra trước. Mở bằng nút
**Open in a new tab** trên tab con Tasks của orchestrator, hoặc bằng
`ofa task open [ID]` (có ID thì chọn sẵn task đó).

### Thao tác của người dùng

Đây là thao tác của bạn, không có lệnh `ofa` nào làm thay. Nút chỉ hiện khi
trạng thái của task cho phép.

| Thao tác | Trên máy tính | Trên điện thoại |
|---|---|---|
| Mở pane | **Open pane** | mở terminal của pane (task trên máy này) |
| Xem thay đổi | **Review changes**: so worktree với commit gốc, gồm cả phần chưa commit (task trên máy này) | chỉ đọc (task trên máy này) |
| Nhắn agent | ô nhắn và **Send** | ô nhắn và **Send** |
| Chạy lại | **Retry** | chạy lại task con, sau một bước xác nhận |
| Tạm dừng, tiếp tục | **Pause**, **Resume** ở dòng **Whole tree:** | menu `⋯` của cây |
| Sửa hạn mức | **Edit limits** | menu `⋯` của cây |
| Dọn worktree | **Clean up worktrees** | chỉ mở hộp thoại dọn trên máy tính |
| Đổi profile Claude | **Change profile** (task đang chạy) | đổi profile, sau một bước xác nhận |

- **Nhắn agent** chỉ khi task đang `running` và pane vẫn chạy đúng agent của nó.
  Nội dung được gõ thành một dòng, tối đa 4096 ký tự.
- **Chạy lại** dành cho task `failed`, `cancelled` hoặc `finished_unreported`.
  Với task con, OFA tạo task mới cùng cha, prompt và agent; nó vẫn theo hạn mức
  và trạng thái tạm dừng, nên có thể phải chờ duyệt hoặc xếp hàng. Cha phải còn
  đang chạy. Mỗi task chỉ chạy lại một lần (bản chạy lại bị từ chối thì không
  tính; chạy lại của bản chạy lại vẫn được). Nếu task `--after` không thành công,
  hãy chạy lại task đó trước. Với task gốc, máy tính mở hộp thoại bắt đầu điền
  sẵn; trên điện thoại hãy tạo task mới.
- **Tạm dừng** chặn khởi động agent mới; agent đang chạy vẫn tiếp tục. Tiếp tục
  thì các task đang xếp hàng khởi động dần khi còn suất.
- **Hạn mức** chỉ sửa được khi cây còn mở; nâng hạn mức phải xác nhận (cả máy
  tính và điện thoại). Nâng hạn mức không tự khởi động task
  đang chờ duyệt. Thêm loại agent được phép chỉ làm trên máy tính.
- **Dọn worktree** chỉ xoá worktree của task `done` hoặc `cancelled` mà Git chứng
  minh đã merge (squash merge bị coi là chưa). Worktree còn thay đổi chưa commit,
  có agent đang bận, hoặc còn task khác chờ tách từ nó được giữ lại kèm lý do.
  Task trên host SSH không được dọn.
- Điện thoại được xác nhận chạy lại và nâng hạn mức theo ngoại lệ trong
  `AGENTS.md` (mục Command Line, quyết định 2026-12-22); xoá worktree luôn xác
  nhận trên máy tính.

### An toàn

- Báo cáo của agent con là dữ liệu không đáng tin; không có văn bản báo cáo nào
  được gõ vào pane khác, và `task show` in từng dòng của nó sau `| `.
- Hạn mức được kiểm ở `tasks::spawn`, không chỉ ở CLI, và độ sâu chặn đệ quy.
- Task chỉ nằm trong ledger của OFA; không ghi vào `state.sqlite3` của
  agent-launcher, nên chưa có trên bảng orchestrator, cổng chất lượng hay review.
- Chi phí chỉ tính được cho Claude và Codex, nên ngân sách chỉ đếm phần đó.
- Hộp thoại `ofa task start` là ngoại lệ đã ghi trong `AGENTS.md` (mục Command
  Line, quyết định 2026-12-21): agent con khởi động không thêm hộp thoại trong
  hạn mức đã xác nhận.
- Chạy OFA ngoài pane Herdr: khi `HERDR_SOCKET_PATH` hoặc
  `HERDR_CLIENT_SOCKET_PATH` được đặt, watcher coi task cục bộ là "không rõ" và
  không hết hạn hay gõ thông báo.

## Lộ trình

| # | Giai đoạn | Cỡ |
|---|---|---|
| 1 | Ledger và timeline cho từng run | M |
| 2 | Persona, ngữ cảnh prompt (issue cha, issue chặn, mục tiêu), persona theo lane fan-out | S–M |
| 3 | Theo dõi chi phí theo run (Claude Code, Codex trên máy cục bộ) | M–L |
| 4 | Công ty, sơ đồ tổ chức, vai trò, ngân sách mềm | L |
| 5 | Điểm kiểm soát `policy` và bước duyệt | M |
| 6 | Routine theo lịch | M |
| 7 | Autopilot 24/7 | L |
| 8 | Cổng chất lượng: e2e (tester-army/e2e) và review code (open-code-review), vòng sửa lỗi tự động | L |
| 9 | Hoàn thiện: chi phí trên máy từ xa (SSH), pre-push hook tuỳ chọn; còn lại: cổng trên host từ xa, WSL/cloud, hook trên host từ xa | S–M |

## Model phụ (assistant)

Một model nhỏ (mặc định Haiku) làm việc nhẹ cho model chính: `condense` rút gọn
dữ liệu thô, `classify` chấm độ ưu tiên và rủi ro, `decide` chọn trong danh sách
ứng viên, `summarize` tóm tắt kết quả run/gate. Agent trong pane gọi
`ofa assist TASK` với văn bản trên stdin (`docs/cli.md`).

- **Tắt mặc định, bật theo từng công ty** (`[assistant] enabled = true`), vì dữ
  liệu rời máy tới nhà cung cấp model. Chạy qua lệnh `claude` của chính bạn, nên
  OFA không giữ API key và không thêm HTTP client.
- Trước khi gửi: bỏ escape terminal và ký tự điều khiển, che các dạng bí mật
  quen thuộc (token GitHub/GitLab/Slack/AWS, `password=`, `Bearer ...`), cắt còn
  tối đa 48 KiB (giữ phần cuối). Model không có công cụ nào, chạy ở thư mục tạm,
  không lưu phiên; đầu vào được đánh dấu là dữ liệu không tin cậy.
- Câu trả lời chỉ được hiển thị hoặc lưu, không bao giờ được thực thi. Tối đa
  8 KiB, quá 60 giây thì dừng.
- Chưa nối vào autopilot: việc chấm điểm đề xuất trong hàng chờ duyệt để sau.

## Tinh chỉnh từng agent và nhiều tài khoản Claude

Mỗi thành viên có thể cố định hoặc để OFA tự chọn AI (`kind`), `model`,
`effort`, `skills` và `profile` Claude cho hợp vai trò và việc được giao.
Mỗi mục có ba trạng thái: **đặt tay** (giá trị cụ thể, luôn thắng), **để trống**
(mặc định của agent) và **`auto`**. `mode = "auto"` coi mọi mục để trống là
`auto`; `mode = "manual"` (mặc định) chỉ dùng những gì đã viết. Một thành viên
không đặt gì thêm hoạt động đúng như trước.

Tự chọn là heuristic theo từ khoá, không gọi model (`agent_pick.rs`):

- **Mức công việc** từ tiêu đề, nhãn, vai trò và persona: có từ nặng (architect,
  design, migration, refactor, security, performance...) là *nặng*; có từ nhẹ
  (typo, docs, readme, rename, chore, lint...) là *nhẹ*; còn lại là *thường*.
- **Model và effort** (chỉ Claude): nhẹ → `haiku`/`low`, thường →
  `sonnet`/`medium`, nặng → `opus`/`high`. Vai trò chỉ review (có quyền review,
  không dispatch) được tăng một bậc effort.
- **AI**: AI đầu tiên cài trên máy chủ theo thứ tự khai báo; không có thì dùng AI
  mặc định của dispatch.
- **Skills**: skill cài trong `~/.claude/skills` có tên trùng một từ của việc,
  hoặc mô tả trùng hai từ; tối đa 3. Prompt được thêm một dòng nêu các skill đó.
- **Profile**: profile claude-swap bật còn nhiều hạn mức nhất (dùng 5 giờ thấp
  nhất, rồi 7 ngày, rồi tên). Profile vừa giao cho agent khác trong 30 phút bị
  xếp sau, để các agent dispatch cùng lúc rải ra nhiều tài khoản.

### Profile Claude (claude-swap)

[claude-swap](https://github.com/thangvofastboy/claude-swap) giữ nhiều tài khoản
Claude thành profile trong `~/.config/claude-cli-profiles` và chạy Claude Code
dưới một profile bằng thư mục `CLAUDE_CONFIG_DIR` riêng (`.sessions/<tên>`). OFA
dùng đúng cơ chế đó cho từng agent, nên hai agent có thể cùng hoặc khác profile.

- OFA chỉ đọc tên profile, danh sách `disabled` và bộ nhớ đệm hạn mức
  (`.usage-cache.json`); **không bao giờ mở tệp profile**, vì đó là thông tin
  đăng nhập.
- Khi dispatch, OFA `export CLAUDE_CONFIG_DIR=<phiên của profile>` trong pane
  rồi mới khởi động agent. Phiên chưa có đăng nhập được chuẩn bị bằng
  `node swap.js run <tên> -- true`; tìm `swap.js` theo `CLAUDE_SWAP_JS`, hoặc
  dưới `~/.claude/plugins` cạnh `.claude-plugin/plugin.json`.
- Phiên đã có `.credentials.json` được dùng nguyên trạng, vì `run` của claude-swap
  ghi đè đăng nhập bằng bản trong profile và sẽ thay token vừa được làm mới của
  agent đang chạy bằng bản cũ. Token làm mới trong phiên chỉ được claude-swap
  đồng bộ ngược khi một phiên `run` kết thúc; chạy `/profile repair <tên>` khi
  không agent nào dùng profile đó.
- Chỉ áp dụng cho agent Claude chạy trên **máy này**: host SSH, cloud và AI khác
  bỏ qua `profile`, `effort`, `skills`.
- Áp dụng cho dispatch của autopilot. Hộp thoại dispatch tay vẫn dùng đúng những
  gì bạn chọn trong hộp thoại.
- **Không có claude-swap** (không có profile nào, hoặc thiếu `swap.js` cho một
  profile chưa từng đăng nhập): agent chạy bằng tài khoản Claude Code đang dùng,
  và hộp thoại bắt đầu task, form trên điện thoại và trang web ẩn các ô profile.
  Riêng `--profile NAME` vẫn bị từ chối, không bao giờ âm thầm chạy bằng tài
  khoản khác.

#### Profile trong cây task

Với `ofa task` (xem [Điều phối bằng agent giám sát](#điều-phối-bằng-agent-giám-sát-ofa-task)):

- **Hộp thoại bắt đầu** (máy tính, điện thoại, web) có hai ô: profile của agent
  giám sát (`Auto` hoặc một profile đang bật) và danh sách profile agent con
  được dùng (`allowed_profiles`). Không chọn gì nghĩa là mọi profile đang bật.
  Agent giám sát được phép dùng một profile nằm ngoài danh sách, vì bạn chọn cả
  hai trong cùng hộp thoại. `ofa task start --profile NAME|auto` và
  `--limit allowed_profiles=a,b` điền sẵn hai ô đó.
- **Tự rải**: agent con Claude không có `--profile` nhận profile dùng ít nhất
  trong danh sách, bỏ qua profile đang có task chạy hoặc vừa giao trong 30
  phút, rồi mới quay lại bất kỳ profile nào trong danh sách. Danh sách không
  trống mà không còn profile nào dùng được thì task khởi động thất bại
  (chạy lại được), không quay về tài khoản mặc định.
- **`ofa task spawn --profile NAME`**: profile trong danh sách thì chạy ngay;
  ngoài danh sách thì task chờ duyệt với lý do `profile_not_allowed`; tên mà
  claude-swap không có hoặc đang tắt thì bị từ chối ngay (thoát mã 1). Codex,
  AI khác và host SSH bỏ qua `--profile`, và câu trả lời có `warning`.
- **Duyệt và chạy lại** có thể chọn profile khác (**Approve as…**,
  **Re-run as…**); duyệt nới cả giới hạn profile cho đúng task đó.
- **Đổi profile của agent đang chạy** (Claude, máy này): Claude Code không đổi
  tài khoản tại chỗ, nên OFA dừng bước đang làm của agent rồi khởi động Claude
  lại trong cùng pane và worktree dưới profile mới, tiếp tục đúng cuộc hội thoại.
  Worktree giữ nguyên. Bạn xác nhận trên máy tính hoặc trên điện thoại (ngoại lệ
  trong `AGENTS.md`, quyết định 2026-12-22). Không có lệnh `ofa` nào đổi profile
  của agent đang chạy, và agent không tự đổi được.
- Điện thoại được nới danh sách profile như nâng hạn mức, sau một bước xác nhận.
- `ofa task list`/`show` và công cụ MCP `task_list`/`task_show` chỉ ghi tên
  profile (`profile`, `launch_profile`, `allowed_profiles`), không có email hay
  mức dùng.

Cài đặt ở Settings › Công ty › Thành viên (chế độ, effort, profile, skill; AI để
`Auto`; model gõ `auto`) hoặc trong tệp công ty. Lệnh `ofa company show --json`
liệt kê phần `tuning` của từng thành viên; mỗi dispatch ghi effort, profile và
skill đã chọn vào timeline của run.
