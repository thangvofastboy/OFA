# OFA Remote cho Android

App native (Kotlin, Jetpack Compose, theme tối) điều khiển OFA từ điện thoại qua
Tailscale. Nó nói đúng API HTTP mà OFA đã phục vụ cho web app điện thoại
(`crates/ofa/src/remote/api.rs`), nên không cần đổi gì phía OFA. Cách bật, ghép đôi
và các giới hạn bảo mật xem `docs/remote.md`.

## Làm được gì

- Ghép đôi bằng quét mã QR (qua Google Play services, không xin quyền camera) hoặc
  nhập địa chỉ và mã sáu số. Lưu nhiều máy tính, mỗi máy một token.
- Tổng quan: công ty, chế độ autopilot, số đề xuất chờ, agent đang chạy hay bị chặn,
  kế hoạch và tóm tắt mới nhất.
- Hàng chờ: duyệt (khi `allow_approve = true`) hoặc từ chối đề xuất.
- Agent: các workspace và trạng thái của chúng.
- Terminal (khi `allow_terminal = true`): xem tab đang focus, phím nhanh (Esc, Tab,
  Ctrl+C/D/Z/L/R, mũi tên...), gõ lệnh. Gõ tiếng Việt bằng Telex/VNI của bàn phím
  được: dòng chữ gửi đi khi bấm Gửi, đã chuẩn hóa NFC.
- Agent: workspace kèm tab và agent; chạm để chuyển máy tính sang đó, mở terminal
  của agent, gửi prompt thẳng cho một agent mà không đổi focus; tạo agent, tab,
  workspace, chia pane. **Action → Chuyển nhanh** nhảy giữa chúng từ terminal.
- Terminal: zoom bằng hai ngón (chữ to hơn bề ngang thì tự xuống dòng), chỉ pane đang
  chọn, cuộn xem lại, giữ màn hình để chọn và copy, Zen mode; **Action → Tất cả phím**
  gửi mọi phím đặc biệt, sắp xếp lại thứ tự và thêm lệnh riêng.
- Tổng quan: usage của profile hiện tại (cả trên header) với nút làm mới, chuyển
  profile claude-swap nhanh, nút Dừng khẩn cấp ở cuối trang.
- Sáu theme tối (Midnight, OFA, AMOLED, Nord, Dracula, Forest), khoá bằng vân tay,
  bong bóng nổi icon OFA báo agent bị chặn và đề xuất chờ duyệt (hỏi máy tính 20 giây
  một lần khi bật).
- Gửi ảnh và tệp cho agent (📎 cạnh ô nhập), mở trang web đang chạy trên máy tính
  (⋮ → Trang web), chọn đáp án khi agent hỏi, gợi ý ✨ từ ô nhập của agent, đổi
  model/effort/advisor, xem context của phiên Claude.
- Thay đổi (⋮ → Thay đổi): các tệp agent đã sửa mà chưa commit, số dòng +/− và diff.
  Tab Agent nhóm agent theo trạng thái: Cần bạn, Đang chạy, Xong, Rảnh. Trong terminal,
  **Thao tác → Tìm** đếm kết quả trên màn hình và trong lịch sử đã tải của pane đang xem.
- Văn bản đã lưu (🔖 cạnh ô nhập): lưu các câu hay gõ, chạm để chèn vào ô nhập,
  hoặc nút gửi để gửi ngay.
- Ngôn ngữ (Cài đặt → Ngôn ngữ): Theo máy, Tiếng Việt hoặc English, đổi ngay không
  cần mở lại app.
- Dừng khẩn cấp, và Quên điện thoại này.

App chỉ gửi yêu cầu tới địa chỉ Tailscale (`100.64/10`, `fd7a:115c:a1e0::/48`), mạng
riêng hoặc chính điện thoại, giống những địa chỉ OFA được phép bind; địa chỉ khác bị
từ chối trước khi kết nối. Token nằm trong bộ nhớ riêng của app, không sao lưu lên
cloud. Khóa bí mật terminal chỉ giữ trong bộ nhớ khi màn hình đang mở.

## Chuẩn bị trên máy tính

```toml
# ~/.config/herdr/ofa-remote.toml
enabled = true
bind = "100.101.102.103"   # `tailscale ip -4` của máy tính
allow_terminal = true      # nếu muốn dùng tab Terminal
```

Điện thoại cài Tailscale (hoặc dùng Tailscale tích hợp, xem dưới), đăng nhập cùng tailnet. Trong OFA chạy `ofa remote open`,
bấm **Tạo mã ghép đôi mới**, rồi trong app bấm **Quét mã QR**.

## Build

AGP 9.5 (Kotlin tích hợp sẵn), Kotlin 2.4.21, Gradle 9.8.2, Compose BOM 2026.09,
compileSdk/targetSdk 37; phiên bản nằm trong `gradle/libs.versions.toml`. Cần Android
SDK (`ANDROID_HOME` hoặc `local.properties` với `sdk.dir`, có platform 37) và JDK 17+.
Lần đầu tạo Gradle wrapper (cần mạng để tải thư viện):

```sh
cd android
gradle wrapper --gradle-version 9.8.2    # hoặc bản gradle 9.8.2 đã có trong ~/.gradle/wrapper/dists
./gradlew testDebugUnitTest              # test địa chỉ, ANSI, gõ tiếng Việt
./gradlew installDebug                   # cài lên điện thoại đang cắm (adb)
```

Đo độ mượt trên bản release (`./gradlew installRelease`): bản debug của Compose chậm
hơn nhiều. Bản release hiện ký bằng khóa debug; cần keystore riêng trước khi phát hành.

Gradle cần `app/libs/tailnet.aar` (không nằm trong git). Tạo nó một lần, và sau mỗi lần
sửa `tailnet/`, từ gốc repo: `just android-tailnet` (cần Go trên PATH và NDK r28 trở lên trong
SDK; gomobile được cài vào `target/gomobile` đúng phiên bản `tailnet/go.mod` ghim). `just apk`
tự chạy bước này. Test phần Go: `cd android/tailnet && go test ./...`.

## Tailscale tích hợp

App có sẵn một node Tailscale riêng (`tailnet/`, `tsnet` đóng gói bằng gomobile), nên điện thoại
tới được máy tính qua tailnet mà không cần app Tailscale hay quyền VPN. Cài đặt › Mạng:

- Công tắc "Tailscale tích hợp", mặc định bật. Chưa từng đăng nhập, hoặc tắt, thì app đi mạng hệ
  thống như trước (app Tailscale riêng vẫn dùng được).
- "Đăng nhập" mở trang đăng nhập Tailscale trong trình duyệt; hoặc dán auth key `tskey-...` rồi bấm
  "Đăng nhập". Key không được lưu; node tự giữ trạng thái đăng nhập trong `files/tailscale`, thư mục
  này không được sao lưu hay chuyển sang máy khác.
- Mỗi điện thoại là một thiết bị mới trong tailnet (tên `ofa-<model>`): ACL của tailnet phải cho nó
  tới máy tính.
- Khoá node hết hạn (mặc định 180 ngày): app báo một thông báo, request lỗi "cần đăng nhập lại"
  tới khi đăng nhập lại trong Cài đặt › Mạng.
- Chỉ điện thoại ARM 64-bit; máy khác hiện "không hỗ trợ" và vẫn dùng mạng hệ thống. Node không
  nạp hay không khởi động được thì chế độ tự tắt và Cài đặt ghi lý do.
- Màn Browser đi qua node bằng proxy của WebView (cần WebView hỗ trợ `PROXY_OVERRIDE`).
- Như mọi client Tailscale, node gửi log chẩn đoán về máy chủ log của Tailscale.

APK release lớn thêm khoảng 22 MB vì `libgojni.so` (arm64).

## Chưa có

Thông báo đẩy tức thì (bong bóng hỏi máy tính 20 giây một lần vì OFA không có máy
chủ đẩy), widget màn hình chính, xem diff/review trên điện thoại, và ảnh trong terminal.
