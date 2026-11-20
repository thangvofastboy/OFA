Status: done 2026-11-20 — M3 shipped (16d90a9f); M1/M2 tap-to-pick closed, see "Kết luận tap-to-pick"
Path: full (new interaction on the phone terminal; Terminal.kt is at ~990 lines)

# Điện thoại: chọn mục trong menu phím mũi tên, và chế độ tập trung

## Vấn đề (user, 2026-11-20)

Bảng settings của plugin tutien (và các menu chọn của Claude Code) vẽ trong pane của Claude, chọn bằng
phím mũi tên. Trên điện thoại: chạm vào dòng không chọn được (tap-to-click chỉ dành cho chương trình đọc
chuột), phải mở bàn phím phụ mới có ↑↓ Enter Esc; chữ nhỏ và bị thanh tab, header che. User: "Khó chọn
mục", "Chữ nhỏ / bị che".

Plan popup Herdr (`2026-11-20-phone-popups.md`) gác lại: bảng tutien không phải popup Herdr.

## Mẫu màn hình (bắt buộc trước khi code nhận menu)

User hoãn chụp tutien. Bản đầu nhắm menu của Claude Code (câu hỏi `❯ 1. Yes`, chọn model `/model`),
chụp bằng `herdr agent read` (chỉ đọc) từ một pane Claude trên máy này, lưu thành fixture text viết tay
trong test. Tutien kiểm lại khi user mở được bảng; nếu nó chỉ đánh dấu dòng chọn bằng màu nền (không có
ký tự con trỏ), bộ nhận cần thêm đường đọc màu từ `Frame` — ghi vào câu hỏi mở, không đoán trước.

## Hành vi mong đợi

1. **Chạm để chọn.** Chỉ ở chế độ chỉ-pane-này (lưới khớp đúng pane; ở chế độ cả tab, dòng có thể thuộc
   pane khác). Chạm trước đi đường cũ (`api.click`); chỉ khi server trả `NoMouse` mới thử menu: tìm mục
   chứa dòng được chạm, gửi |Δ| lần ↓/↑ (Δ đếm theo **mục**, không theo dòng — mục có thể nhiều dòng).
   **Không gửi Enter khi chạm**, kể cả chạm vào mục đang chọn; Enter nằm trên hàng phím. Sau khi gửi, chờ
   frame kế tiếp và kiểm con trỏ đã tới mục đó; không tới thì báo nhẹ, không gửi thêm.
   Kiểm revision frame trước khi gửi như tap-to-click (màn hình đổi → không gửi).
2. **Hàng phím điều hướng.** Một công tắc trong Actions bật hàng phím gọn ↑ ↓ ← → Enter Esc Tab ngay trên
   ô nhập (không tự hiện/ẩn theo việc nhận menu — tránh layout nhảy). Dùng lại hàng phím của `Keys.kt`
   (`KeyStore`) và đường gửi phím hiện có, không viết hàng phím thứ hai.
3. **Tập trung.** Mục "Tập trung" trong Actions bật cùng lúc chỉ-pane-này + Zen (không ép Vừa màn hình —
   user có thể đang phóng chữ to); bấm lại trả về tuỳ chọn trước đó.

## Thiết kế

- `remote/MenuPick.kt` (mới, thuần, test JVM): dùng lại `Prompt.kt` — `choices(lines)` đã nhận các lựa
  chọn đánh số; mở rộng nó (hoặc thêm hàm cạnh nó) để trả cả **chỉ số mục đang có con trỏ** và **dải dòng
  của từng mục**, thay vì viết bộ nhận thứ hai. `pick(lines, tappedRow): Int?` trả số bước có dấu (âm =
  ↑), null khi dòng ngoài menu hoặc không thấy con trỏ. Giới hạn bước bằng số mục (không bao giờ quá).
- `Terminal.kt`: trong nhánh `ClickRefusal.NoMouse` gọi `MenuPick`; có kết quả thì gửi phím qua cùng hàng
  đợi `inputs` (giữ thứ tự với chữ đang gõ). Hàng phím điều hướng và Tập trung đặt trong `MenuBar.kt`
  (mới) để `Terminal.kt` chỉ thêm vài dòng nối. `check-file-size` không quét `.kt`, nhưng vẫn giữ
  `Terminal.kt` dưới 1000 dòng theo quy ước; vượt thì tách `TerminalActions` ra file riêng.
- `TermOptions`: thêm `navKeys`, giữ saver tương thích (`getOrElse`) như `wrap`.
- Strings en/vi: `focus_mode`, `nav_keys`, thông báo con trỏ không tới.
- Không đổi server: phím đi qua `/api/terminal/input` hiện có.

## Rủi ro

- Nhận nhầm menu (dòng code có `>` ở đầu, prompt shell `> `): chỉ nhận khi `choices()` thấy ≥ 2 mục đánh
  số và đúng một mục mang dấu con trỏ; dòng ô nhập (`inputBox`) bị loại. Sai thì chỉ là vài phím mũi tên,
  không bao giờ Enter.
- Màn hình đổi giữa lúc gửi: kiểm revision; sau khi gửi kiểm con trỏ.
- Menu không đánh số (tutien?) chưa được hỗ trợ ở bản đầu — hàng phím vẫn dùng được.

## Kiểm thử

JVM test cho `MenuPick` với fixture chụp thật: câu hỏi Claude Code, `/model`, mục nhiều dòng, dòng ngoài
menu, prompt shell không bị nhận, không có con trỏ → null, bước không vượt số mục.
`./gradlew testDebugUnitTest assembleDebug`; thử tay trên điện thoại với menu Claude Code (và tutien khi
có).

## Thứ tự (advisor round 2)

Câu hỏi đánh số của Claude Code đã có chip trả lời (`Terminal.kt` ~dòng 464, `choices()` → gửi số), và
Claude Code nhận phím số trực tiếp. Tap-to-pick chỉ đánh số vì vậy gần như trùng; thứ user thật sự cần
(bảng tutien) có lẽ không đánh số và chưa có mẫu. Nên làm M3 trước — hàng phím + Tập trung dùng được với
mọi menu phím mũi tên, không cần nhận dạng. M1/M2 chờ mẫu tutien: khi có, thiết kế lại theo cách bảng đó
đánh dấu con trỏ (ký tự hay màu nền). Không gửi phím vào pane của user để chụp mẫu; fixture viết tay phải
ghi "chưa kiểm với màn thật".

Tập trung là một cờ riêng `focus` phủ lên (khi bật: coi như pane-only + Zen), không ghi đè `paneOnly`/`zen`
của user, nên tắt Tập trung tự trả lại tuỳ chọn cũ. Đổi pane-only hoặc Zen bằng tay khi đang Tập trung thì
tắt Tập trung trước rồi áp thay đổi. Rời Zen bằng nút X cũng tắt Tập trung. Cờ lưu trong saver như `wrap`
(thêm ở cuối, `getOrElse`).

## Phases

| Task | Nội dung | Model / effort |
| --- | --- | --- |
| M3 (làm ngay) | `MenuBar.kt`: công tắc hàng phím điều hướng (dùng lại `Keys.kt`) + Tập trung, strings | sonnet / medium |
| M1 (chờ mẫu) | Fixture tutien + `MenuPick` (dùng lại/mở rộng `choices()`) + test | sonnet / medium |
| M2 (chờ M1) | Nối `NoMouse` → menu, kiểm con trỏ sau khi gửi | opus / medium (đường gửi input) |

M2 và M3 cùng sửa `Terminal.kt`: chạy tuần tự, không song song. Mỗi task: review bởi model mạnh hơn (tối đa 3 vòng), rồi gradle gate, commit theo phase.

## Câu hỏi mở

1. Tutien đánh dấu dòng chọn bằng ký tự hay chỉ màu nền? Chờ mẫu từ user.

## Kết luận tap-to-pick (2026-11-20)

Đọc mã nguồn plugin tutien (`~/.claude/plugins/cache/tutien/tutien/0.3.5/hooks/pane.tsx:548-620`): bảng
Cài đặt là một pane mod của Claude Code gồm lưới `Button` (mỗi mục 2–6 nút xếp ngang, `flexWrap`), mục
đang chọn đánh `✓` trong nhãn, còn nút đang focus do Claude Code tô (không có ký tự con trỏ). Điều hướng là
lưới hai chiều Tab/mũi tên, không phải danh sách đánh số một cột, nên đếm số lần ↑/↓ từ chỗ chạm không suy
ra được và không kiểm được con trỏ đã tới chưa. M1/M2 đóng: hàng phím điều hướng + Tập trung (M3) là cách
dùng bảng này trên điện thoại; câu hỏi đánh số của Claude Code đã có chip trả lời.
