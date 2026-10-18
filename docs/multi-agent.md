# Định hướng multi-agent

herdr-vgui chuyển trọng tâm sang **điều phối nhiều agent**: không chỉ hiển thị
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
  herdr-vgui, khoá theo `runs.id` và UUID của kho mã.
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
// crates/herdr-vgui/src/company/model.rs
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
`run_e2e`, `run_code_review`, `push_branch`, `open_pr`, `merge`, `close_issue`,
`stop_agent`, `delete_worktree`, `spend_over_soft_budget`. Mặc định an toàn:
đọc và chạy kiểm tra là `auto`, ghi ra ngoài (push, PR, merge, xóa) là `confirm`.
Autopilot hiện chỉ có chế độ **có giám sát** (xem "Chế độ tự chạy"): nó không
tự làm hành động nào, kể cả ở mức `auto`; mọi đề xuất vào hàng chờ duyệt và chỉ
chạy khi bạn duyệt, với tư cách người dùng, nên `deny` vẫn chặn và `confirm`
được coi là đã xác nhận bằng chính lần duyệt đó.

```toml
[permissions]
dispatch = "auto"
run_e2e = "auto"
run_code_review = "auto"
create_fix_task = "auto"
push_branch = "confirm"
merge = "confirm"
delete_worktree = "deny"

[repos."~/src/shop".permissions]
merge = "auto"   # ghi đè cho riêng kho này
```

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
repo = "~/src/shop"       # đường dẫn hoặc remote; trống = workspace đang chọn
issue = "label:ready"     # "#123", "label:TÊN" hoặc từ trong tiêu đề
prompt = "Triage new issues"
member = "ada"            # agent, model, persona, host lấy từ thành viên
persona = "code-reviewer" # các khoá sau ghi đè thành viên
kind = "claude"
model = "opus"
host = "builder"          # ID hoặc nhãn host

[autopilot]               # chính sách của autopilot có giám sát
max_concurrent = 2        # 0–32; chỉ đề xuất dispatch khi ít agent hơn
allow_merge = false       # đề xuất merge run đã Approved
merge_method = "squash"   # merge | squash | rebase
ready_labels = ["ready"]  # rỗng = không issue nào sẵn sàng
snooze_minutes = 60       # đề xuất bị từ chối vắng mặt bấy lâu (tối đa 10080)
```

Chế độ của autopilot (`off` hoặc `supervised`) **không** nằm trong tệp: nó ở
ledger, nên sửa tệp không bao giờ bật autopilot.

Mục tiêu của kho (hoặc của công ty, nếu kho không đặt) được thêm vào phần ngữ
cảnh của prompt dispatch. Công ty đang chọn lưu trong `company.json` ở thư mục
trạng thái; `herdr-vgui company use SLUG` ghi tệp này và app đang chạy tự theo.

**Ledger** — `herdr-vgui/ledger.sqlite3` (WAL, migration riêng):

| Bảng | Nội dung |
|---|---|
| `run_meta` | run, kho mã, công ty, thành viên, persona, routine, trạng thái duyệt |
| `timeline` | sự kiện theo run: dispatch, prompt, điểm khôi phục, ghi chú review, kết luận, merge, bị từ chối, cảnh báo/tạm dừng ngân sách, bật/tắt autopilot |
| `cost_samples` | token vào/ra/cache và chi phí ước tính theo run và model |
| `scan_cursor` | vị trí đã quét của từng tệp transcript |
| `routine_fires` | lịch sử chạy routine |
| `autopilot_state` | autopilot của từng công ty: chế độ (`off`/`supervised`), lý do dừng |
| `autopilot_proposals` | hàng chờ duyệt: trạng thái `pending`/`approved`/`rejected`/`expired`/`failed`, thời điểm tạo và quyết định, công ty, khoá chống trùng, đề xuất dạng JSON (tối đa 4 KiB), kết quả |

Trạng thái duyệt: `Running → NeedsReview → ChangesRequested ⇄ NeedsReview →
Approved → Merged`, chuyển trạng thái bằng hàm thuần `review::transition`.

## Module

| Module | Vai trò |
|---|---|
| `company/` | model, nạp và kiểm tra, sửa TOML, cây tổ chức, công ty đang chọn |
| `policy/` | `Actor`, `Intent`, `authorize() -> Result<Grant, Denied>` |
| `ledger/` | store, migration, timeline, trạng thái duyệt, chi phí |
| `cost/` | quét `~/.claude/projects/**/*.jsonl` và `~/.codex/sessions`, gán cho run, bảng giá |
| `personas/` | ~12 persona lập trình đóng gói sẵn (từ agency-agents, MIT) |
| `routines/` | bộ phân tích cron 5 trường, bộ lập lịch theo timer GPUI |
| `autopilot/` | `plan()` thuần, hàng chờ duyệt, runner 30 giây, service orchestrator không cần view |

`policy::authorize` kiểm tra lần lượt: kho mã được phép → mức quyền của hành
động (`auto`/`confirm`/`deny`) → quyền của vai trò →
nhánh được bảo vệ → bước duyệt đã Approved (với merge) → số agent song song →
ngân sách cứng và trần chi tiêu của vai trò. Mỗi lần từ chối được ghi vào timeline.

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
- **Cài đặt › Công ty:** kho mã, nhánh bảo vệ, vai trò, thành viên, ngân sách,
  autopilot (chế độ, nhãn sẵn sàng, số agent cùng lúc, đề xuất merge, cách
  merge, thời gian tạm hoãn), tài khoản GitHub.

## Dòng lệnh

`company`, `org`, `persona`, `cost`, `budget`, `timeline RUN`,
`review verdict approve|changes --run ID`, `task dispatch ITEM --member NAME`,
`routine`, `autopilot [status]|queue|stop`. Mọi lệnh có `--json` và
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
- Lần chạy bị lỡ khi app đóng được bỏ qua. `catch_up = "once"` cho routine
  chạy một lần khi mở app, ở phút bị lỡ gần nhất, nếu phút đó sau lần chạy
  theo lịch cuối cùng đã ghi; routine chưa từng chạy thì không bù.
- Run đã dispatch từ routine mang tên routine trong `run_meta.routine` và
  trong payload của mục `dispatched` trên timeline.
- `routine_fires.outcome` là `due`, `caught_up` hoặc `manual` (Run now trong
  Cài đặt › Công ty, hay `herdr-vgui routine run NAME`).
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
- **Trạng thái hiện tại: chỉ chế độ có giám sát.** Chế độ tự động hoàn toàn
  (tự làm hành động mức `auto` không cần duyệt) **chưa được triển khai**. Ở
  chế độ `supervised`, autopilot chỉ lập kế hoạch và đề xuất; mỗi dispatch,
  prompt, task sửa lỗi, merge, push hay PR nó đề xuất vào hàng chờ duyệt và chỉ
  chạy sau khi bạn duyệt trong app (từng mục hoặc "Approve selected"), với tư
  cách `Actor::User` qua `policy::authorize`.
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
    chỗ `max_concurrent` trừ số agent đang làm; run do herdr-vgui dispatch mà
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
  - *Dừng khẩn cấp* (cửa sổ, chip, `herdr-vgui autopilot stop`): tắt chế độ
    của mọi công ty ngay, dừng đồng bộ, cho các đề xuất đang chờ hết hạn. Merge
    đã gửi tới GitHub vẫn hoàn tất ở đó.
  - Timeline của autopilot (bật/tắt, tóm tắt mỗi lần kế hoạch đổi, tạm dừng
    ngân sách, quyết định) nằm trong ledger dưới run `autopilot:<slug>`.
- **Giới hạn cần biết:** agent tự `git push` từ shell của nó nên app không chặn
  tuyệt đối được. Giảm thiểu bằng chính sách trong prompt, pre-push hook tuỳ chọn
  theo từng worktree, và branch protection của GitHub. Danh tính agent dựa trên
  biến môi trường của ô nên vai trò chống được nhầm lẫn của agent, không chống
  được kẻ tấn công cùng tài khoản máy.

## Cổng chất lượng cho task phần mềm

Với công ty/dự án phát triển phần mềm, mỗi run có thể bật hai cổng chạy sau khi
agent báo xong. Cả hai chỉ **gọi CLI bên ngoài** (cài trên máy chủ chạy agent),
không nhúng runtime vào app; app đọc báo cáo JSON trên worker thread và ghi kết
quả vào timeline. Hành động của cổng đi qua ma trận quyền (`run_e2e`,
`run_code_review`, `create_fix_task`).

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
khoá nó đặt. `e2e` và `code_review` là công tắc hoặc bảng có `enabled` (TOML
không cho một khoá vừa là giá trị vừa là bảng). Biến môi trường chỉ ghi
**tên**; giá trị lấy từ môi trường của bạn và chỉ truyền cho tiến trình con:

```toml
[gates]
max_rounds = 3            # 1–10
severity = "high"         # info | low | medium | high | critical
code_review = true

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

Trạng thái hiện tại: cổng tự chạy khi agent của một run (do herdr-vgui
dispatch, trên máy này) chuyển từ đang làm sang rảnh lần đầu, hoặc khi bấm
**Run gates** trên thanh cổng của tab Agent; e2e chạy trước rồi tới review.
Cổng chạy trên host từ xa, chế độ `delegate`, `ocr session compare` (hiện chỉ
so số nhận xét giữa các vòng) và ghi token của cổng vào `cost_samples` còn để
sau. `herdr-vgui gate status --run ID` đọc trạng thái từ ledger;
`herdr-vgui gate run e2e|review --run ID` chạy qua app.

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
| 9 | Hoàn thiện: chi phí trên máy từ xa, pre-push hook | S–M |
