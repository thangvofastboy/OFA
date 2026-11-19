Status: draft 2026-11-19
Path: full (UI render core; native QA and screenshots required)

# Desktop: bớt CPU khi terminal đổi (cache khung cửa sổ, bớt việc mỗi tick)

## Số đo (perf, bản release, một pane có spinner, 2026-11-19)

OFA ~15% của một nhân; luồng UI ~65% trong đó. Vẽ terminal ~5–6%; taffy + `Style::refine` +
`Window::draw` + huỷ element ~10%; việc mỗi tick (`tick_toasts`, `poll_browser`, `poll_endpoints`,
`usage_segment`, dòng system load, `i18n::lookup`, `regions::same_cells`) ~5%; malloc/free 10–15%
(phần lớn từ việc dựng lại cây element).

## Cơ chế hiện tại

- Cập nhật chỉ-surface: `Endpoint::poll` → `only_surface_changed` (`state.rs:242-343`) →
  `Redraw::Terminal` → `redraw_terminal` (`window.rs:400`) → notify `surface_signal` → render gốc.
- `HerdrWindow` là view gốc; GPUI 0.3.10 render view gốc không cache ở mọi lần vẽ
  (`gpui-pre-0.3.10/src/window.rs:3720`). Chỉ sidebar được bỏ qua nhờ `sidebar::cached_view`.
- Bản cập nhật tới ở frame kế qua `poll_on_frame` (`window.rs:448-463`), chạy **toàn bộ** `tick`
  (`window.rs:498-644`); cộng timer 16 ms → `tick` ~60–70 lần/giây.
- `poll_on_frame` (`window.rs:448-464`, đã đọc tận mắt) móc vào mọi frame nhưng chỉ chạy `tick` khi
  một endpoint có bản cập nhật hoặc group terminal đổi: khi có spinner, `tick` chạy theo nhịp cập nhật.
- **Đã đo (2026-11-19, `herdr agent list` 4 lần/giây, 1 agent đang chạy):** trong 10 s `tokens` đổi
  40/40 lần hỏi, `revision` 40/40, `terminal_title` 10. Token đổi là `hs_working` (spinner của một plugin
  Herdr `hs_*`), đổi ≥ 4 lần/giây. Mỗi lần là snapshot mới → `Redraw::Window` → `cx.notify()` → dựng lại
  cả cửa sổ và sidebar. Người đọc: `sidebar/tokens.rs:114-131` (token, `terminal_title*`),
  `window/status_bar.rs:590-605` (chỉ `model`, `effort`), `plugin_values.rs:60-64`,
  `orchestrator/tab.rs:544` (`terminal_title_stripped`), `remote_browser/window.rs:53-59` (token
  workspace).

## Thiết kế chọn: A — cache khung cửa sổ

`ChromeView { window: WeakEntity<HerdrWindow>, part }`, `part` ∈ {ApplicationBar, Titlebar, StatusBar,
Strip(GroupId)}; mỗi view chỉ giữ danh tính, trong render của nó gọi lại `render_titlebar` /
`render_status_bar` / `render_tab_strip` qua `window.update`. Không đẩy props + notify từ trong
`HerdrWindow::render` (notify trong lúc vẽ chỉ có tác dụng frame sau). Terminal ở nguyên trong
`HerdrWindow::render`: painter, `regions`, canvas bounds/options, `TerminalInputHandler`, mouse handler
không đổi → vẽ / hit-test / IME vẫn chung hình học. Invalidation: tổng quát `invalidate_sidebar` thành
một hàm notify sidebar và mọi chrome view ở mỗi lần HerdrWindow notify.

Bác B (tách terminal thành entity): notify con cũng đánh dấu tổ tiên bẩn, view gốc vẫn render; cache
cha re-render làm mọi region vẽ lại (`regions.rs:362-433`); dời ~400 dòng terminal sang entity khác
đe doạ quy tắc chung hình học mà không lợi gì.

## Phases

- **P0 đo (không đổi hành vi):** sau feature `integration-test` thêm `Counts.redraw_terminal`,
  `redraw_window`, `chrome_renders`; đo với spinner Claude thật số Terminal vs Window redraw/giây;
  perf ở zen mode (trần lợi ích của A); test headless "N tick rảnh không notify". Kết quả quyết định thứ
  tự P2/P3.
- **P1 cổng rẻ, giữ thứ tự `tick`:** `poll_on_frame` chỉ chạy `tick_surface` (poll endpoint, theo
  focus/tab, group terminals, `discard_composition`, resize, `report_focus`); timer tick chạy
  `tick_surface` rồi phần còn lại. `poll_browser`: kiểm `any` trước khi dựng `HashSet`.
  `observe_agent_work`, `forget_closed_workspaces`, `update_workspace_pr` gate bằng `Arc::ptr_eq`
  snapshot (mẫu `menu/pr.rs:142-150`). `tick_toasts` thoát sớm khi không có toast (kiểm
  `notifications::tick` không có side effect khi rỗng). `i18n::capitalized`: bỏ `Mutex<HashMap>` toàn
  cục.
- **P2 chrome cached views:** `window/chrome_view.rs` mới, field `chrome` (đúng thứ tự sorted, thêm vào
  fixture `sidebar/layout_tests.rs:656`); dọn strip view của group đã đóng trong `forget_gone_strips`;
  chỉ chạm call site trong `render.rs` (916 dòng) và `tab_strip.rs` (970) để không vượt 1000. Test theo
  mẫu `sidebar_cache.rs`: 3× `redraw_terminal` + vẽ → chrome render không đổi; `cx.notify` → +1 mỗi part;
  kéo tab / đổi tên vẫn render lại; đóng group bỏ strip view. `performance.rs` assert chrome_renders.
- **P3 (làm trước P2, vì số đo trên cho thấy `Redraw::Window` ở nhịp spinner):** `Redraw::Sidebar`
  cho snapshot chỉ khác ở `terminal_title*` hoặc ở token agent ngoài `model`/`effort` (thanh trạng thái
  đọc hai khoá này); notify sidebar view và `surface_signal`, không notify HerdrWindow. Comparator phân
  rã đủ trường như `only_surface_changed`. Kiểm `plugin_values.rs`, `orchestrator/tab.rs:544` và
  `remote_browser` đọc token ở tick (không cần notify) hay ở render (cần). Thứ tự mới: P0 (đo
  bằng `just test-perf` trong sandbox, không mở OFA thứ hai trên daemon thật), P1, P3, rồi P2.

## Rủi ro

- Chrome cũ nếu một input không notify; giá trị phụ thuộc thời gian (`usage resets_in(now)`) cần notify
  riêng từ `tick`.
- Thứ tự ghi/đọc của strip đảo (render trong prepaint, sau `HerdrWindow::render`): liệt kê mọi ghi của
  `render_tab_strip` (reveal, `strip_navigation_fits`, drag) so với mọi đọc sau đó trong `render.rs`.
- Cache key gồm bounds: resize / sidebar slide render lại chrome (đúng, tốn một frame).
- `window.refresh()` xoá mọi cache (`worktree_banner.rs:96`, `orchestrator/view/conversation/scrollbar.rs:38`).

## Kiểm thử

- Mỗi phase: `just ci`, `just lint-linux`; test headless như trên; perf trước/sau bằng bản release có
  line tables (`target/profiling`).
- QA trên cửa sổ thật + ảnh trước/sau: pane spinner (CPU, status bar/tab vẫn cập nhật, đếm ngược usage),
  độ trễ gõ phím, chọn chữ (trong/ngoài terminal, popup, gạch chân link), IME (terminal, ô đổi tên tab,
  popup), popup/menu, kéo/hiện/đóng tab, tab tách cửa sổ, tab gộp vào titlebar, cửa sổ hẹp
  (Back/Forward ẩn, toast ẩn < 180 px), zen mode (vào/ra, slide), split, đổi theme, sidebar thu gọn,
  overlay reconnecting.

## Câu hỏi mở

1. Không mở OFA thứ hai trên daemon thật (một client thứ hai chạy auto-update, remote listener,
   Discord bridge, resize pane). P0 dùng `just test-perf` trong sandbox; hỏi user trước vì nó mở cửa sổ.
2. Ngưỡng làm/bỏ P2: đo perf trên app đang chạy, 20 s bình thường và 20 s zen mode (zen ẩn chrome) với
   cùng spinner. Nếu chênh lệch < 2% của một nhân thì bỏ P2.
