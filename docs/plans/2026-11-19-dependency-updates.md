Status: draft 2026-11-19
Path: full (3+ code files; child processes; UI)

# Desktop: cập nhật Herdr/plugin không còn kẹt "Updating...", có tiến trình

## Vấn đề (user xác nhận: kẹt "Updating...")

- Lúc mở app, `auto_update_dependencies` (`crates/ofa/src/dependencies_panel.rs:88`) chạy tuần tự
  `herdr update`, `herdr plugin update --yes`, rồi `claude plugin update <id>` cho từng plugin (máy user:
  48 plugin, đo được > 120 s). `dependencies::run` (`dependencies.rs:177`) dùng `Command::output()` không
  có hạn chót: một lệnh treo (mạng, chờ đăng nhập) giữ `busy = true` mãi.
- Khi `busy`, dialog chỉ hiện chữ "Updating..." đứng yên, nút Update bị ẩn và click bị bỏ qua
  (`dependencies_panel.rs:51`, `:450-477`).
- `update_plugins` dừng ở plugin lỗi đầu tiên; các plugin sau không được cập nhật.
- Audit updater (2026-11-19):
  1. `check()` lúc khởi động (`herdr --version`, `claude plugin list --json`) cũng không có hạn chót →
     dialog không bao giờ mở, auto-update không bao giờ chạy.
  2. `dependencies.pending` (cài tool qua workspace) chỉ được xoá khi `dialog_response` khớp về; một
     `request_dialog` khác hoặc reconnect làm nó kẹt `Some` mãi → `busy` mãi (`dependencies_panel.rs:196`).
  3. Việc chạy hàng phút nằm trong `background_executor().spawn` → chiếm luồng của pool nhỏ của GPUI.
  4. Daemon khởi động bằng `daemon::executable()`, còn version/update dùng `herdr` theo PATH của login
     shell → có thể so sánh/cập nhật nhầm binary.
  5. `process::run_bounded` khi hết giờ chỉ kill tiến trình con trực tiếp; cháu giữ pipe → rò luồng đọc.

## Hành vi mong đợi

- Dialog khi đang cập nhật: thanh tiến trình `progress::bar` (kiểu `Working(fraction)`, có animation) +
  dòng "Đang cập nhật 12/50: superpowers@claude-plugins-official"; bước Herdr hiện
  "Đang cập nhật Herdr…" với `Progress::Busy`.
- Mỗi lệnh có hạn chót: `--version` / `plugin list` 20 s; `herdr update` 5 phút; `herdr plugin update`
  5 phút; mỗi `claude plugin update` 2 phút. Hết giờ → tiến trình (cả nhóm) bị kill, bước đó tính là lỗi
  "hết giờ sau 2 phút", các bước sau vẫn chạy.
- Plugin lỗi không chặn plugin khác. Kết thúc: "Đã cập nhật 47/48 plugin. Lỗi: x@y (hết giờ)".
- Khi đang chạy, nút Update hiện "Đang cập nhật…" (disabled) thay vì biến mất; dialog mở lại vẫn thấy tiến
  trình.
- Lúc mở app: auto-update không mở dialog khi thành công (như cũ); vẫn có tiến trình nếu user mở dialog.

## Thiết kế

- `dependencies.rs`: `run` → `process::run_bounded(program, args, login_env vars, "", timeout, 64 KiB)`.
  Thêm `login_env::vars() -> Vec<(OsString, OsString)>` (cùng nguồn với `apply`). Herdr luôn chạy bằng
  `daemon::executable()` (#4).
- `update_plugins(ids, report: impl FnMut(Step))` gọi `report` trước mỗi plugin; trả
  `Summary { updated, failed: Vec<(String, Error)> }` thay vì dừng ở lỗi đầu.
- Tiến trình: `Arc<Mutex<Progress>>` (`done, total, current: String`) chung giữa luồng chạy và panel.
  Panel đọc nó khi render; hàm `tick` của window gọi `cx.notify()` khi `done`/`current` đổi (đã thức mỗi
  tick, không thêm timer).
- Chạy trên `std::thread` riêng (tên `ofa-dependencies`), gửi kết quả qua oneshot về
  `cx.spawn` chờ bằng `background_executor().timer` poll 100 ms? Không: dùng `async-channel`/`futures`
  oneshot đã có trong workspace (kiểm ở bước 3) để không giữ luồng pool (#3).
- `pending` (#2): thêm hạn chót 30 s và xoá khi connection generation/boot đổi.
- `process::run_bounded` (#5): Unix `process_group(0)`, hết giờ kill cả nhóm (`killpg`), như
  `login_env.rs:222`. Ảnh hưởng mọi caller → test riêng.

## File bị chạm

`crates/ofa/src/dependencies.rs`, `dependencies_panel.rs`, `dependencies/` (tests mới
`dependencies/tests/updates.rs`), `login_env.rs`, `process.rs` (+ `process/tests/group.rs`),
`daemon.rs` (chỉ dùng `executable()`), i18n vi tsv cho chuỗi mới, `docs/user-guide.md` nếu có mục cập nhật.

## Rủi ro

- `process_group(0)` đổi cách mọi caller của `run_bounded` nhận tín hiệu: Ctrl-C của terminal không còn
  tới con (app GUI không có terminal, chấp nhận). Windows: không đổi.
- Plugin update chạy lâu vẫn chạy dù đóng dialog (đúng ý); thoát app khi đang chạy → luồng bị bỏ, tiến
  trình con bị kill khi nhóm nhận SIGHUP? Không chắc → kill nhóm khi app quit qua `on_app_quit`.
- File size: `dependencies_panel.rs` (~500 dòng) ổn.

## Kiểm thử

- Unit: `update_plugins` tiếp tục sau lỗi và báo đủ; hết giờ thành lỗi đúng loại (dùng `sleep 5` với
  hạn 100 ms); `run_bounded` kill cả cháu (`sh -c 'sleep 30 & sleep 30'`, kiểm cháu chết).
- Headless GPUI: panel khi busy hiện bar + dòng "n/total", nút disabled không biến mất.
- `just ci`; thử tay: mở app với 48 plugin, xem tiến trình chạy, rút mạng giữa chừng → lỗi hết giờ, không kẹt.

## Câu hỏi mở

1. Có cho bấm "Dừng" giữa chừng không? Mặc định: không ở bản này.
