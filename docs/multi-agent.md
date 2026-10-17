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
    spend_cap_usd: Option<Decimal> }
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
Autopilot chỉ tự làm những hành động ở mức `auto`; hành động ở mức `confirm`
được xếp vào hàng chờ duyệt thay vì chặn cả autopilot.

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

**Ledger** — `herdr-vgui/ledger.sqlite3` (WAL, migration riêng):

| Bảng | Nội dung |
|---|---|
| `run_meta` | run, kho mã, công ty, thành viên, persona, routine, trạng thái duyệt |
| `timeline` | sự kiện theo run: dispatch, prompt, điểm khôi phục, ghi chú review, kết luận, merge, bị từ chối, cảnh báo/tạm dừng ngân sách, bật/tắt autopilot |
| `cost_samples` | token vào/ra/cache và chi phí ước tính theo run và model |
| `scan_cursor` | vị trí đã quét của từng tệp transcript |
| `routine_fires` | lịch sử chạy routine |
| `autopilot_state` | autopilot của từng công ty: bật, lý do tạm dừng |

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
| `autopilot/` | `plan()` thuần, runner 30 giây, service orchestrator không cần view |

`policy::authorize` kiểm tra lần lượt: kho mã được phép → mức quyền của hành
động (`auto`/`confirm`/`deny`) → quyền của vai trò →
nhánh được bảo vệ → bước duyệt đã Approved (với merge) → số agent song song →
ngân sách cứng và trần chi tiêu của vai trò. Mỗi lần từ chối được ghi vào timeline.

## Giao diện

- **Thanh bên:** bộ chuyển công ty, chấm trạng thái autopilot.
- **Thanh trạng thái:** chip autopilot với nút **Dừng khẩn cấp** (một chạm),
  chip ngân sách (vàng khi vượt mức mềm, đỏ khi vượt mức cứng).
- **Tab "Công ty":** sơ đồ tổ chức, bảng run theo trạng thái duyệt, chi phí,
  routine, autopilot (bật bằng một hộp thoại xác nhận liệt kê các rào chắn).
- **Orchestrator:** timeline, thanh duyệt, chi phí cho từng run; hộp thoại
  dispatch có chọn persona, thành viên và ngữ cảnh.
- **Fan-out:** chọn persona cho từng lane.
- **Cài đặt › Công ty:** kho mã, nhánh bảo vệ, vai trò, thành viên, ngân sách,
  chính sách autopilot, tài khoản GitHub.

## Dòng lệnh

`company`, `org`, `persona`, `cost`, `budget`, `timeline RUN`,
`review verdict approve|changes --run ID`, `task dispatch ITEM --member NAME`,
`routine`, `autopilot status|stop|start`. Mọi lệnh có `--json` và `--window`.
`autopilot stop` chạy ngay; `autopilot start` chỉ mở hộp thoại xác nhận.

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
- **Giới hạn cần biết:** agent tự `git push` từ shell của nó nên app không chặn
  tuyệt đối được. Giảm thiểu bằng chính sách trong prompt, pre-push hook tuỳ chọn
  theo từng worktree, và branch protection của GitHub. Danh tính agent dựa trên
  biến môi trường của ô nên vai trò chống được nhầm lẫn của agent, không chống
  được kẻ tấn công cùng tài khoản máy.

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
| 8 | Hoàn thiện: chi phí trên máy từ xa, pre-push hook | S–M |
