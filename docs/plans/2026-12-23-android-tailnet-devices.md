Status: plan reviewed 2026-12-23
Path: full (5+ file code, chạm ranh giới JNI của node Tailscale)
Branch: feat/android-tailnet-devices
Base: 53e8b3c83602965353426e7ab787c961a61557c4 (P1.T1, P2.T1, P3.T1)

# Danh sách thiết bị tailnet trong Cài đặt Tailscale (Android)

## Mục tiêu và phạm vi

Trong thẻ "Built-in Tailscale" (Cài đặt › Mạng), khi node đã đăng nhập và đang chạy, có nút
**Thiết bị** mở một sheet liệt kê các máy trong tailnet: ai đang trực tuyến, tên, hệ điều hành,
IP tailnet. Sheet tự làm mới mỗi 3 s khi đang mở và app ở foreground, có nút làm mới tay.

Làm:
- Go (`android/tailnet`): hàm xuất `Peers() (string, error)` trả JSON có giới hạn, lấy từ
  `lc.Status`, chỉ gồm các trường trong danh sách trắng bên dưới.
- Kotlin: `Tailnet.devices()` gọi Go trên `Dispatchers.IO` (không dùng `worker` đơn luồng, để
  một lần đọc 3 s không chặn login/start), parse thành `TailnetDevice`.
- UI: nút trong `TailnetSettings`, `ModalBottomSheet` liệt kê, chuỗi en + vi.

Không làm: chọn exit node, ping, "máy này là host OFA", tên chủ sở hữu (user/login), tag, kéo
để làm mới (nút làm mới là đủ), lệnh `ofa` CLI (tính năng chỉ ở điện thoại, CLI desktop không
liên quan), sửa `docs/` người dùng (chưa có trang nào mô tả màn Tailscale tích hợp).

Lệch so với brief: `Peers() (string, error)` thay vì `Peers() string`. gomobile biến `error`
thành Exception, nên UI phân biệt được "node không chạy"/"lỗi đọc" với "tailnet rỗng" mà không
cần chuỗi đặc biệt. Lỗi vẫn qua `recoverInto` như các export khác.

## Hành vi mong đợi

JSON (mảng, đã sắp xếp: máy này trước, rồi online trước offline, rồi tên không phân biệt hoa thường,
rồi `dns`):

```json
[
  {"name":"pixel-8","dns":"pixel-8.tail1234.ts.net","os":"android","ips":["100.64.0.5","fd7a:115c:a1e0::5"],"online":true,"lastSeen":0,"self":true},
  {"name":"thang-laptop","dns":"thang-laptop.tail1234.ts.net","os":"linux","ips":["100.64.0.2"],"online":true,"lastSeen":0,"self":false},
  {"name":"old-mac","dns":"old-mac.tail1234.ts.net","os":"macOS","ips":["100.64.0.9"],"online":false,"lastSeen":1766450000,"self":false}
]
```

Quy tắc định hình (hàm thuần `shape(st *ipnstate.Status) []device` trong `peers.go`):
- `name`: nhãn đầu của `DNSName` (bỏ dấu chấm cuối); rỗng thì `HostName`.
- `dns`: `DNSName` bỏ dấu chấm cuối.
- `ips`: `TailscaleIPs` dạng chuỗi, tối đa 4.
- `online`: `PeerStatus.Online`; với máy này là `st.BackendState == "Running"`.
- `lastSeen`: Unix giây của `LastSeen`; 0 khi online hoặc `LastSeen.IsZero()`.
- `self`: true chỉ cho `st.Self`. `st.Self == nil` thì bỏ qua; `st.Peer == nil` thì chỉ có self.
- Lọc như `tailscale status` (tailscale.com@v1.106.7 `cmd/tailscale/cli/status.go:246-252`): bỏ peer
  `ShareeNode`, và bỏ exit node Mullvad (`ExitNodeOption && !ExitNode && DNSName` kết thúc bằng
  `mullvad.ts.net.`).
- Giới hạn: tối đa 500 thiết bị (`shortcut:` comment, nâng khi có tailnet lớn hơn), mỗi chuỗi
  cắt ở 255 rune.
- Không bao giờ xuất: `PublicKey`, `ID`/`NodeID`, `Addrs`, `CurAddr`, `Relay`, `PeerRelay`,
  `PeerAPIURL`, `SSH_HostKeys`, `CapMap`, `KeyExpiry`, `UserID`, `Location`. Struct riêng có tag
  JSON là danh sách trắng, không marshal `PeerStatus`.

`Peers() (out string, err error)` (tên kết quả để `recoverInto` gán được): node không chạy → lỗi `tailnet: the node is not running` (giống `Login`); `lc.Status`
với timeout 3 s lỗi → trả lỗi đó; panic → lỗi qua `recoverInto`.

Kotlin:
- `data class TailnetDevice(name, dns, os, ips: List<String>, online, lastSeen: Long, self)`.
- `parseDevices(json: String): List<TailnetDevice>` thuần, dùng `org.json` như phần còn lại của app;
  trường thiếu lấy mặc định, phần tử không phải object bị bỏ, JSON hỏng thì ném `JSONException`;
  giữ thứ tự Go đã sắp.
- `Tailnet.devices(): List<TailnetDevice>`: chặn; `!supported || !started` → ném `notReady()`;
  ngược lại `parseDevices(GoNode.peers())`. Chỉ gọi ngoài UI thread.
- `osKind(os): OsKind` (enum `Phone`, `Computer`, `Other`): `android`/`iOS` → Phone;
  `linux`/`windows`/`macOS` → Computer; khác → Other; không phân biệt hoa thường. UI chọn icon
  (`Smartphone`, `Computer`, `Devices`) theo enum.

UI:
- `TailnetSettings`, nhánh `phase == Running`: thêm `OutlinedButton` "Thiết bị" (icon `Devices`)
  phía trên nút Đăng xuất, mở sheet. Nhánh khác không có nút.
- Sheet: `ModalBottomSheet(containerColor = Popup.sheetColor, shape = Popup.sheetShape)` như
  `SettingsDialog` (sheet chồng sheet Cài đặt). Đầu sheet: tiêu đề "Thiết bị trong tailnet",
  dòng "3/5 đang trực tuyến", `IconButton` làm mới.
- Mỗi dòng: chấm 8dp (`Palette.good` online, `Palette.muted` offline), icon OS, tên đậm, nhãn
  "Điện thoại này" nếu `self`, dòng phụ `os · Trực tuyến` hoặc `os · Thấy lần cuối 5 phút trước`
  (`DateUtils.getRelativeTimeSpanString`, tự bản địa hoá) hoặc `os · Ngoại tuyến` khi `lastSeen == 0`.
  Mỗi IP là một text bấm được: copy vào clipboard (dùng lại `copyText` ở
  `TermCapture.kt`), Toast `R.string.copied` chỉ khi API < 33 (từ 33 hệ thống tự báo).
- Làm mới: `LaunchedEffect(refreshKey, running)` + `lifecycle.repeatOnLifecycle(STARTED)` (mẫu ở
  `HubScreen.kt:187`), vòng lặp: `withContext(Dispatchers.IO) { runCatching { Tailnet.devices() } }`,
  rồi `delay(3_000)`. Effect có key `refreshKey` và `phase == Running`. Nút làm mới tăng `refreshKey`;
  mỗi lần đọc nằm trong một `Mutex` cấp file (chung cho mọi lần mở sheet), nên lần đọc bị huỷ (Go vẫn chặn tới timeout 3 s)
  và lần mới không chồng lệnh `Status`. Rời sheet
  hoặc app xuống nền thì dừng.
  Giữ danh sách cũ khi một lần đọc lỗi và hiện dòng lỗi bên dưới nó.
- Trạng thái: đang tải lần đầu (`CircularProgressIndicator`); `status.phase != Running` → "Tailscale
  tích hợp chưa kết nối." và ngừng gọi; lỗi → "Không đọc được danh sách thiết bị." (không hiện lỗi Go thô, có thể chứa URL localapi); chỉ có máy
  này → "Không có thiết bị nào khác trong tailnet." (vẫn hiện dòng máy này).

Chuỗi mới (en / vi), chèn sau `tailnet_logout`; nút làm mới dùng lại `R.string.refresh`, toast dùng `R.string.copied`:
| key | en | vi |
|---|---|---|
| `tailnet_devices` | Devices | Thiết bị |
| `tailnet_devices_title` | Tailnet devices | Thiết bị trong tailnet |
| `tailnet_devices_online` | %1$d of %2$d online | %1$d/%2$d đang trực tuyến |
| `tailnet_devices_empty` | No other devices on this tailnet. | Không có thiết bị nào khác trong tailnet. |
| `tailnet_devices_error` | Couldn\'t read the devices. | Không đọc được danh sách thiết bị. |
| `tailnet_devices_not_running` | Built-in Tailscale is not connected. | Tailscale tích hợp chưa kết nối. |
| `tailnet_device_self` | This phone | Điện thoại này |
| `tailnet_device_online` | Online | Trực tuyến |
| `tailnet_device_offline` | Offline | Ngoại tuyến |
| `tailnet_device_seen` | Seen %1$s | Thấy lần cuối %1$s |

## File, module bị chạm

- `android/tailnet/peers.go` (mới): `device` struct, `shape`, `Peers()`.
- `android/tailnet/peers_test.go` (mới).
- `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/Tailnet.kt`: `Tailnet.devices()`,
  `GoNode.peers()` (~10 dòng; file 443 dòng).
- `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/TailnetDevices.kt` (mới):
  `TailnetDevice`, `parseDevices`, `OsKind`/`osKind`, composable `TailnetDevicesSheet`.
- `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/TailnetSettings.kt`: nút + state mở sheet.
- `android/app/src/main/res/values/strings.xml`, `android/app/src/main/res/values-vi/strings.xml`.
- `android/app/src/test/java/io/github/thangvofastboy/ofa/remote/TailnetDevicesTest.kt` (mới).
- `android/app/libs/tailnet.aar`: build lại bằng `just android-tailnet`; không track trong git.

## Rủi ro

- Ranh giới JNI: panic trong Go phải không lọt qua; `Peers()` dùng `defer recoverInto(&err)`.
  Node bị `Stop` giữa chừng: `running()` lấy con trỏ dưới `mu`, `lc.Status` sau đó trả lỗi; không
  giữ `mu` trong lúc gọi Status (giống `SelfName`).
- Lộ dữ liệu: chỉ tên, OS, IP tailnet của chính tailnet người dùng, hiện trên máy họ; không log,
  không gửi đi. Khoá, endpoint, relay bị loại bằng struct danh sách trắng; test kiểm tra JSON không
  chứa chúng.
- Đầu vào không tin cậy: `HostName`/`OS` do máy peer tự khai; cắt độ dài ở Go, Compose chỉ hiện
  text (không link, không HTML).
- Hiệu năng: `Status` cục bộ mỗi 3 s chỉ khi sheet mở và app ở STARTED; chạy trên IO, không chạm
  `worker`. 500 thiết bị × ~200 B ≈ 100 KB/lần, chấp nhận được.
- AAR không có trong git: build Kotlin (kể cả unit test) cần AAR mới có `peers`. P1 phải build lại
  AAR trước P2; `just apk` đã chạy `android-tailnet` trước. Cần mạng tới proxy.golang.org và NDK ≥ r28.
- Nền tảng: chỉ Android arm64 (như node hiện tại); `Tailnet.supported == false` thì không có nút.
- Sheet chồng sheet: hai `ModalBottomSheet` lồng nhau là mẫu M3 hợp lệ; cần thử trên máy thật
  (back đóng sheet trên trước).

## Kiểm thử

- Go, `cd android/tailnet && PATH=$HOME/.local/go1.27.5/bin:$PATH`: `gofmt -l .` rỗng, `go vet ./...`,
  `go test ./...`. `peers_test.go`: thứ tự (self, online, tên hoa thường, dns hoà); tên lấy từ
  DNSName, rơi về HostName; dấu chấm cuối; `lastSeen` 0 khi online/rỗng; `Self == nil`;
  `Peer == nil`; bỏ `ShareeNode`; bỏ exit node Mullvad (giữ Mullvad đang chọn làm exit node);
  cắt 500 thiết bị và 255 rune (không vỡ UTF-8); tối đa 4 IP; JSON marshal không chứa
  `nodekey:`, `PublicKey`, `Addrs`, `Relay`; `Peers()` khi không có node trả lỗi, không panic.
- Tuỳ chọn: thêm kiểm tra `Peers()` có self vào `TestLiveLifecycle` (chỉ chạy với auth key thật).
- AAR: `just android-tailnet`.
- Kotlin: `cd android && ./gradlew testDebugUnitTest --tests '*TailnetDevicesTest*'` rồi
  `./gradlew testDebugUnitTest lintDebug`. `TailnetDevicesTest`: parse đủ trường, thiếu trường ra
  mặc định, bỏ phần tử không phải object, JSON hỏng ném, giữ thứ tự, `osKind` theo bảng.
- Gate repo: `just check-file-size`, `git diff --check`. Không có thay đổi Rust nên không cần `just ci`
  cho Rust; ghi rõ nếu không chạy.
- Thử tay (APK, điện thoại arm64 đã đăng nhập): nút chỉ hiện khi Running; sheet mở, máy này đứng
  đầu có nhãn; tắt Tailscale trên laptop → trong ≤ 5 s chấm chuyển xám và hiện "Thấy lần cuối";
  bấm IP → clipboard; back đóng sheet thiết bị trước sheet Cài đặt; xoay màn; tiếng Việt; đăng xuất
  khi sheet mở → trạng thái "chưa kết nối".

## Câu hỏi mở (mỗi câu có mặc định)

1. Hiện máy đã hết hạn key (`Expired`)? Mặc định: không thêm trường; nó hiện offline như máy khác.
2. Chu kỳ làm mới? Mặc định 3 s.
3. Copy IP nào khi bấm? Mặc định: đúng IP được bấm (mỗi IP là một mục riêng).

## Phases

| Task | File | Việc | Xong khi | Khó | Nghiêm trọng | Người làm | Review | Song song |
|---|---|---|---|---|---|---|---|---|
| P1.T1 | `android/tailnet/peers.go`, `peers_test.go` | `device`, `shape`, `Peers()` theo mục Hành vi; test trước | `gofmt -l .` rỗng, `go vet ./...`, `go test ./...` xanh; `just android-tailnet` ra AAR | thường | có (JNI, lộ dữ liệu) | `opus` high | `opus` high + advisor | — |
| P2.T1 | `Tailnet.kt`, `TailnetDevices.kt` (model, parse, osKind), `TailnetDevicesTest.kt` | `GoNode.peers`, `Tailnet.devices`, `parseDevices`, `osKind`; test trước | `./gradlew testDebugUnitTest --tests '*TailnetDevicesTest*'` xanh | thường | không | `sonnet` medium | `opus` medium | — |
| P3.T1 | `TailnetDevices.kt` (sheet), `TailnetSettings.kt`, `strings.xml` ×2 | Nút, sheet, vòng làm mới, trạng thái, copy IP, chuỗi en+vi | `cd android && ./gradlew --offline testDebugUnitTest -q && ./gradlew --offline lintDebug -q` xanh; `just check-file-size`; mọi key mới có ở cả hai `strings.xml` | thường | không | `sonnet` medium | `opus` medium | — |

P1 phải xong (có AAR mới) trước P2; P3 sửa chung `TailnetDevices.kt` với P2 nên chạy sau P2.
Mỗi phase build được và test xanh riêng. Nhánh Exit cũng sửa `Tailnet.kt` và `strings.xml`: giữ diff ở đó tối thiểu. Cuối: build APK (`just apk`) cho user thử tay.

## As built

- Sheet nằm ngoài nhánh Running của `TailnetSettings` (sau `if (!enabled) return`), nên khi node
  dừng lúc sheet đang mở thì sheet ở lại và báo "chưa kết nối" thay vì biến mất.
- `lastSeen` là 0 (không bỏ trường) khi `LastSeen.IsZero()`: giữ đủ 7 trường cố định.
- Làm mới tay: một lần bấm huỷ lần đọc đang chạy và đọc lại sau `Mutex` (không phải bỏ qua lần bấm).
  Hành vi Mutex khi huỷ là suy từ cách `withContext` chờ code chặn, chưa quan sát thực tế.
- Copy IP dùng lại `copyText` (`TermCapture.kt`), vốn đánh dấu clip là nhạy cảm từ API 33.
- Gate đã chạy: Go `gofmt -l` rỗng, `go vet`, `go test` xanh; `just android-tailnet` (AAR có `peers()`);
  `./gradlew --offline testDebugUnitTest -q` (591 test, 0 lỗi), `./gradlew --offline lintDebug -q`
  (exit 0; chỉ cảnh báo PluralsCandidate như các chuỗi cũ); `just check-file-size`; `git diff --check`.
  Chưa chạy: đường `Tailnet.devices()` → Go thật, chính cái sheet (sheet chồng sheet, back, poll,
  copy/toast), assertion tuỳ chọn trong `TestLiveLifecycle` (không thêm). Chưa thử trên điện thoại.
