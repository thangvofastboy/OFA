Status: SHELVED 2026-11-20 — the tutien settings pane is drawn inside the Claude pane, not a Herdr popup (user corrected). Kept for a future real popup need.
Path: full (server API + phone UI; input routing)

# Điện thoại thấy và thao tác được popup của Herdr

## Vấn đề

Plugin Herdr (vd tutien) mở bảng settings dạng popup đè lên terminal (`PaneSurfaceFrame.popup`,
`ClientShellPopupSurface { terminal_id, title, width, height, frame, mouse_reporting, … }`). Trên điện
thoại:
- `/api/terminal` và feed chỉ gửi lưới **bên dưới** popup (`crates/ofa/src/remote/screen.rs:257` "the
  phone is shown the grid under a popup, never the popup itself").
- Chạm khi có popup bị từ chối (`Reason::Popup`, chuỗi "Đóng popup trên máy tính trước").
- Gõ phím / cuộn đi vào pane đang focus bên dưới (`send_to_focused`, `screen.rs:159`), không vào popup.

## Hành vi mong đợi

- Khi máy tính có popup đang mở, màn hình điện thoại hiện một sheet trượt lên (gần full chiều cao) với
  tiêu đề popup và lưới của nó (cùng renderer ANSI, cùng bảng màu), terminal bên dưới vẫn ở sau.
- Ô nhập, phím (Enter, Esc, mũi tên, Tab, số), cuộn và chạm trong sheet đi vào popup — giống app desktop
  (`InputTarget::Popup` → `send_popup_input`).
- Nút **Esc** (không gọi là "Đóng": không popup nào chắc chắn đóng bằng Esc) gửi Esc vào popup; popup
  đóng trên máy tính thì sheet tự biến mất ở frame kế tiếp.
- Desktop cũ không gửi trường popup → điện thoại như hiện tại.

## Thiết kế

Server (`crates/ofa/src/remote/`):
- `terminal.rs`: `Screen` thêm `popup: Option<PopupScreen { title, terminal_id, cols, rows, ansi }>`
  dựng bằng `render(&popup.frame, …)`; revision gồm cả popup (đổi popup → frame mới). JSON thêm khoá
  `popup` (vắng khi không có). Cắt độ dài title.
- `screen.rs`: `screen()` gửi lưới bên dưới như cũ (pane_only áp cho lưới dưới) kèm `popup`.
  Input **phải nêu đích**: request gõ/cuộn/chạm của sheet mang `popup: "<terminal_id>"` (chạm thêm
  revision của popup); server chỉ gửi `send_popup_input` khi popup đang mở có đúng `terminal_id` đó,
  sai thì từ chối (`popup_changed`) — không bao giờ đoán theo "popup đang mở lúc nhận request" (popup
  mở ngay trước lúc gửi sẽ hút chữ dành cho agent; popup đóng ngay trước lúc bấm Esc sẽ gửi Esc vào
  agent). Request không có `popup` giữ nguyên định tuyến tới pane như hiện tại (APK cũ, trang web).
  `aim()` (click): nhận thêm cờ "chạm trong popup"; khi có, tính ô trong lưới popup và gửi
  `InputTarget::Popup`; chạm vào lưới dưới khi có popup vẫn bị từ chối như cũ.
- `api.rs`: `/api/terminal/click` thêm trường tuỳ chọn `"popup": true`; stream `screen` mang `popup`.
- `docs/remote.md`: mô tả trường mới.
- Tests: render popup + revision đổi khi popup đổi; type/scroll/click đi popup khi có popup, đi pane khi
  không; chạm lưới dưới khi có popup vẫn refused.

Điện thoại (`android/.../remote/`):
- `Models.kt`: `Screen.popup: PopupScreen?` (parse, vắng = null).
- `PopupSheet.kt` (mới; `Terminal.kt` đã 990 dòng, không nhồi thêm): `ModalBottomSheet` vẽ lưới popup
  bằng cùng `parseAnsi`/render như terminal, ô nhập + hàng phím rút gọn, chạm → `api.click(…, popup =
  true)`, nút Đóng → gửi Esc. Hiện khi `screen.popup != null`, tự đóng khi null.
- `Terminal.kt`: chỉ thêm một dòng gọi `PopupSheet` (và tách helper dựng frame ra file mới nếu cần để
  dùng chung, không nhân đôi code render).
- Tests JVM cho logic thuần (lựa chọn phím, cắt text); parse JSON không test được (org.json stub).

Lý do loại popup trước đây (`163bfd92`, plan tap 2026-11-12): `screen()` chỉ dựng lưới không popup
nên chạm khi có popup phải từ chối — giới hạn phạm vi, không phải lo ngại bảo mật.

Kiểm tra trước khi code: `surface_revision` đã đổi khi popup đổi chưa; giới hạn kích thước phản hồi
(`/api/terminal`, feed) đủ cho hai lưới. Task định tuyến input là nghiêm trọng (opus high, test trước).
Trang web điện thoại (`assets`) không đổi ở bản này.

Thứ tự: chờ cleanup P1 (agent đang chạy trên cùng cây làm việc) xong và commit trước khi sửa Rust.

## Rủi ro

- Sai đích input: gõ vào popup khi người dùng tưởng đang gõ vào agent. Sheet che terminal và ghi rõ tiêu
  đề popup; input chỉ đi popup khi server thấy popup **tại thời điểm nhận request**.
- Popup ở máy khác host / pane_only: popup thuộc cả tab; vẫn hiện dù pane_only.
- Kích thước: popup có thể rộng hơn điện thoại → dùng cùng chế độ Fit/Xuống dòng của terminal.
- File size: `screen.rs`, `terminal.rs` kiểm tra trước khi thêm; tách module nếu gần 1000.

## Kiểm thử

`just ci` (Rust), `./gradlew testDebugUnitTest assembleDebug`; thử tay với plugin tutien: mở settings
popup trên máy tính → điện thoại hiện sheet, gõ/chọn/Esc, popup đóng → sheet biến mất.

## Câu hỏi mở

1. Popup có `mouse_reporting = false`: chạm có gửi click không? Mặc định: chỉ gửi khi popup đọc chuột,
   như pane (`MouseRefusal::NoMouse`).
