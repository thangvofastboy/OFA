Status: implemented 2026-12-30 (review clean after 2 rounds)
Path: full

# Sidebar: tiêu đề phiên Claude và nhánh git trong dòng agent

## Mục tiêu và phạm vi

User (2026-12-30): trong thông tin agent ở sidebar bên trái, thêm option hiển thị tên
tính năng đang làm (tiêu đề phiên Claude) và nhánh git. Cả hai là công tắc bật/tắt
trong Settings, mặc định tắt.

Làm:
- Hai cài đặt mới, mặc định `false`:
  - `show_agent_session_titles`: dưới tên agent Claude hiện tiêu đề phiên của nó.
  - `show_agent_branches`: dưới tên agent hiện nhánh git của workspace chứa agent.
- Hai dòng bật/tắt trong Settings › Sidebar, cạnh nhóm sub-agent.
- `ofa config set show_agent_session_titles true` (và `show_agent_branches`), như
  `show_sub_agents`; dòng trong `docs/cli.md` nếu bảng key liệt kê từng key.
- Ví dụ config, README/user docs chỗ nhắc `show_sub_agents` thì nhắc thêm hai key này.

Không làm:
- Không đọc transcript, không thêm poller hay I/O mới: tiêu đề lấy từ
  `terminal_title_stripped` daemon đã gửi (xem "Nguồn tiêu đề").
- Không đổi layout token của Herdr (`[sidebar_layout]`), không thêm token mới.
- Không đọc nhánh theo cwd riêng của pane (không chạy git mới); dùng nhánh của
  workspace mà daemon đã gửi.
- Không hiện tiêu đề cho agent không phải Claude.
- Không sửa Herdr. Không thêm vào app Android (câu hỏi mở 2).

## Hành vi mong đợi

Agent Claude ở workspace `OFA`, nhánh `feat/purge-finished-runs`, tiêu đề terminal
`✳ Xoá run cũ trong ledger` (stripped: `Xoá run cũ trong ledger`):

| title | branch | Dòng phụ dưới nội dung row agent |
|---|---|---|
| tắt | tắt | (không có, như hiện nay) |
| bật | tắt | `Xoá run cũ trong ledger` |
| tắt | bật | `feat/purge-finished-runs` |
| bật | bật | `feat/purge-finished-runs · Xoá run cũ trong ledger` |

- Dòng phụ là một dòng chữ nhỏ màu muted, cắt `…` khi dài, đúng một dòng.
- Thiếu một phần thì chỉ hiện phần có; thiếu cả hai thì không thêm dòng.
- Agent codex/gemini…: chỉ nhánh (nếu bật). Workspace không phải repo git (branch
  None): chỉ tiêu đề.
- Agent trên host SSH: như máy local (cả hai field đến từ snapshot của endpoint đó).
- Tiêu đề là thứ Claude Code tự đặt cho phiên (`aiTitle`), thường đặt một lần đầu phiên
  và ít đổi theo việc đang làm (phiên viết plan này: 1819 dòng `ai-title` cùng một chữ).
  Không hứa `/rename` sẽ hiện: chỉ hiện nếu Claude Code đưa nó vào tiêu đề terminal.
- Tiêu đề là văn bản không tin cậy: làm sạch giống cách `sidebar/tokens.rs` đang hiện
  `TerminalTitleStripped` (cùng helper/text role), giới hạn 120 ký tự, chỉ khoảng trắng
  → coi như không có.

## Code bị chạm (crates/ofa/src)

- `config.rs`: hai field trong `Config` (đúng thứ tự sorted), default `false`, field
  `Option<bool>` trong struct settings, apply (mẫu `show_sub_agents_all`). File đang 907
  dòng: giữ dưới 1000.
- `config/preferences.rs`: `Preference::ShowAgentBranches(bool)`,
  `Preference::ShowAgentSessionTitles(bool)` ↔ key TOML.
- `control/remote_class.rs` ~250: thêm hai key vào allow-list giống `show_sub_agents`.
- `settings_window/pages/sidebar.rs` ~246-271: hai dòng toggle, chuỗi qua `tr()`, bản
  dịch trong `i18n/vi/*.tsv`.
- Nguồn tiêu đề: `ClientShellAgent.terminal_title_stripped` có sẵn trong snapshot
  (`herdr-protocol/src/wire.rs`). Đã đối chiếu 2026-12-30 trên 3 phiên Claude đang chạy:
  giá trị này trùng đúng `aiTitle` cuối trong transcript (`Tần suất đồng bộ dữ liệu
  Avalara`, `Lỗi trên production`, `Tailscale trong app PC`). Chỉ dùng khi
  `agent.agent == Some("claude")` (agent khác/shell để tiêu đề là prompt `user@host:~/dir`).
- Nguồn nhánh: `ClientShellWorkspace.branch` (wire.rs:381) của workspace có
  `workspace_id == agent.workspace_id` trong cùng snapshot.
- Hàm thuần `agent_extra(agent, snapshot, show_title, show_branch) -> Option<String>`
  (trong `sidebar/agents.rs` hoặc module nhỏ mới), ghép `nhánh · tiêu đề`.
- `state/quiet.rs`: `SidebarReads::Agents { titles: bool }` hiện giữ cả `terminal_title`
  thô (glyph trạng thái `✳`/`◐` đổi theo trạng thái) lẫn bản stripped. Đổi thành enum
  `Titles { None, Stripped, Raw }`: `Raw` khi token `TerminalTitle` được cấu hình,
  `Stripped` khi chỉ `TerminalTitleStripped` hoặc option tiêu đề bật, `None` khi không.
  Với `Stripped`, `quiet()` xoá `terminal_title` thô trước khi so sánh, để đổi glyph không
  làm vẽ lại sidebar. `sidebar_reads()` (`sidebar/render/agent_rows.rs:111`) chọn mức.
  Nhánh là field của `ClientShellWorkspace` nên vốn đã được so sánh.
- Dòng phụ: KHÔNG chèn vào `lines`. `lines` không rỗng nghĩa là "row cấu hình" và thay
  thế row mặc định (`sidebar/row.rs:342`). Thêm field `extra` vào `AgentRow`
  (`sidebar/cell.rs`), điền trong `agent_cell` (`sidebar/render/agent_rows.rs:170`). Vẽ
  nó là một dòng muted truncate dưới nội dung hiện có của row, ở mọi chỗ vẽ `AgentRow`:
  `sidebar/row.rs` (đường chung, cả nhánh `configured_lines`) và `fn agent` trong
  `sidebar/layouts/{herdr,minimal,orca,superset}.rs`. Chiều cao (`text_lines` ở
  `sidebar/row.rs` ~347, và tính toán tương ứng trong layouts / `sidebar/metrics.rs` /
  sticky nếu có) cộng thêm một dòng khi có `extra`, từ cùng một chỗ cho vẽ và hit-test.
- Đổi một trong hai cài đặt làm sidebar (cached view) vẽ lại như các toggle sidebar khác.
- Docs: `crates/ofa/config-gpui.example.toml`, `crates/ofa/README.md` hoặc
  `docs/user-guide.md` chỗ nói sub-agent, `docs/cli.md` nếu liệt kê key.

## Rủi ro

- Hiệu năng: không I/O mới; chỉ đọc field có sẵn khi vẽ. Option tiêu đề bật làm đổi chữ
  tiêu đề không còn quiet → vẽ lại sidebar khi chữ đổi (hiếm). Đổi glyph vẫn quiet.
- Layout: row cao thêm một dòng có thể lệch hit-test, scroll, sticky header nếu có chỗ
  tính chiều cao riêng. Test layout bắt buộc, cho cả 4 layout.
- Tương thích config: key mới, mặc định false; config cũ đọc được. Theo đúng mẫu
  `show_sub_agents_all` cho cách bản cũ gặp key lạ.
- Riêng tư: chỉ hiện trong cửa sổ máy này; không gửi ra phone/peer.

## Kiểm thử

- `agent_extra`: 4 tổ hợp bảng trên; agent không phải Claude chỉ nhánh; workspace không
  có nhánh chỉ tiêu đề; không có gì → None; ký tự điều khiển/bidi/zero-width bị bỏ;
  quá 120 ký tự cắt `…`; tiêu đề chỉ khoảng trắng → không có.
- `sidebar_reads()`/`quiet()`: option bật → `Stripped`; đổi chỉ glyph trong
  `terminal_title` thô là quiet; đổi chữ trong `terminal_title_stripped` không quiet;
  token `TerminalTitle` cấu hình → `Raw` như cũ; không gì → `None` như cũ.
- Config: đọc/ghi hai key, mặc định false, `Preference` round-trip (mẫu
  `config/tests/sub_agents_all.rs`).
- remote_class: hai key ghi được từ xa như `show_sub_agents`.
- Settings: toggle phát đúng `Preference` (mẫu `settings_window/controls/tests/sub_agents*.rs`).
- Sidebar layout (headless): với mỗi layout, row có `extra` cao hơn đúng một dòng, click
  vào dòng phụ chọn đúng pane (mẫu `sidebar/layout_tests`). Test mới trong file topic mới,
  ví dụ `sidebar/tests/agent_extra.rs`.
- Gate: `just format`, clippy, test liên quan, `just check-sorted`, `check-i18n`,
  `check-file-size`; cuối cùng `just ci` đầy đủ trên develop sau khi gộp. `just
  test-sidebar` cần desktop — ghi CHƯA CHẠY nếu không chạy.
- Thử tay: bật hai option, sidebar có agent Claude và agent khác, cửa sổ hẹp, row cấu
  hình `[sidebar_layout.agents]`, cả 4 layout.

## Câu hỏi còn mở (mặc định)

1. Một dòng phụ ghép `nhánh · tiêu đề` hay hai dòng riêng? Mặc định: một dòng ghép.
2. PcSettings.kt (phone) có cần hai key không? Mặc định: không, trừ khi nó đang liệt kê
   đủ các toggle sidebar.

## Phases

Một phase (P1), một nhánh `feat/sidebar-agent-extra`. Các task chạm file khác nhau nhưng
T3 phụ thuộc T1 (config field) và T2 (hàm `agent_extra`), nên chạy tuần tự trong một
agent để tránh xung đột.

| Task | File | Việc | Xong khi | Độ khó / nghiêm trọng | Làm | Review |
|---|---|---|---|---|---|---|
| P1.T1 | config.rs, config/preferences.rs, control/remote_class.rs, settings_window/pages/sidebar.rs, i18n/vi, docs | hai key + toggle + allow-list + docs | test config/remote_class/settings xanh; check-i18n 0 lỗi | pattern có sẵn / thường | sonnet medium | opus medium |
| P1.T2 | sidebar/agents.rs (hoặc mới), state/quiet.rs, sidebar/render/agent_rows.rs (`sidebar_reads`) | `agent_extra`, enum `Titles` | test `agent_extra`, quiet xanh | logic mới / thường | opus medium | opus high |
| P1.T3 | sidebar/cell.rs, sidebar/row.rs, sidebar/layouts/*.rs, agent_rows.rs (`agent_cell`) | field `extra`, vẽ + chiều cao ở 4 layout | layout tests xanh cho 4 layout | nhiều file / thường | opus medium | opus high |

Gộp thành một agent opus medium làm T1→T3 tuần tự (cùng worktree), một lượt review opus
high trên toàn diff.
