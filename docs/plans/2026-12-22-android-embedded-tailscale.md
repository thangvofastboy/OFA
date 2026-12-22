Status: implemented 2026-12-22 (feat/android-embedded-tailscale); review round 1 (opus) fixed, round 2 by advisor; P0 by source reading only, nothing run on a phone
Path: full

# Tailscale tích hợp trong OFA Remote (Android)

## Mục tiêu và phạm vi

Điện thoại kết nối tới OFA trên máy tính qua tailnet mà không cần cài hay mở app Tailscale,
không cần quyền VPN. App nhúng một node Tailscale userspace (`tsnet`, Go, đóng gói bằng
`gomobile bind`) và đăng nhập ngay trong app.

Làm:
- Node Tailscale riêng của app, chạy trong process app, trạng thái lưu ở bộ nhớ riêng của app.
- Đăng nhập bằng link (mở trình duyệt) hoặc dán auth key `tskey-...`.
- Công tắc "Tailscale tích hợp" trong Cài đặt, mặc định bật. Ba trạng thái định tuyến:
  - Tắt, hoặc chưa từng đăng nhập, hoặc máy không hỗ trợ: Direct,
    đi mạng hệ thống như hiện nay (người đang dùng app Tailscale riêng không bị ảnh hưởng khi nâng cấp).
  "Đã từng đăng nhập" là một pref riêng `tailnet_logged_in`: đặt khi node đạt Running lần đầu, xoá khi
  đăng xuất. Không suy từ thư mục trạng thái (tsnet ghi thư mục ngay khi Start, trước khi đăng nhập;
  một lần đăng nhập bỏ dở không được đẩy người dùng app Tailscale riêng vào NotReady).
  - Bật + đã từng đăng nhập + node Running: Proxy, mọi kết nối tới địa chỉ tailnet (100.64/10,
    fd7a:115c:a1e0::/48, tên MagicDNS của peer) đi qua node của app.
  - Bật + đã từng đăng nhập + node chưa Running (đang khởi động, cần đăng nhập lại): NotReady.
- API, terminal stream, thông báo nền (BubbleService) và màn Browser (WebView) đều đi qua node.
- Phần Go chỉ đóng gói cho `arm64-v8a`. APK hiện có thư viện native cho cả 4 ABI (`arm64-v8a`,
  `armeabi-v7a`, `x86`, `x86_64`, đã kiểm `unzip -l dist/OFA-Remote-0.3.35-android.apk`), nên KHÔNG
  đặt `abiFilters`: máy khác ABI vẫn cài và chạy app, chỉ không nạp được `libgojni.so`
  (kiểm `Build.SUPPORTED_ABIS` chứa `arm64-v8a` trước khi chạm bất kỳ lớp gomobile nào; không dựa vào
  bắt `UnsatisfiedLinkError`, vì lần chạm thứ hai lớp đã lỗi static init ném lỗi khác) và mục Tailscale tích hợp hiện "không hỗ trợ trên máy này".

Không làm:
- PC: không đổi gì. PC vẫn dùng `tailscaled` hệ thống; OFA PC vẫn bind địa chỉ Tailscale của máy.
- Không hỗ trợ control server tuỳ chỉnh (Headscale), không exit node, không Taildrop.
- Wake-on-LAN (UDP broadcast trong LAN) không đi qua tailnet, giữ nguyên.
- `LinearApi.kt` gọi Linear qua internet, không đụng.

Người dùng: chủ máy dùng app OFA Remote trên điện thoại Android.

## Hành vi mong đợi

1. Lần đầu, công tắc bật, chưa đăng nhập. Cài đặt hiện "Tailscale tích hợp: chưa đăng nhập",
   nút "Đăng nhập" và ô "Auth key (không bắt buộc)".
   - Bấm "Đăng nhập", ô trống: node khởi động, nhận `BrowseToURL`
     `https://login.tailscale.com/a/abc123`, app mở link bằng `Intent.ACTION_VIEW`. Người dùng đăng
     nhập trong trình duyệt, quay lại app; trạng thái thành "Đã kết nối · ofa-pixel-8 · 100.88.1.7".
   - Dán `tskey-auth-xxxx` rồi bấm "Đăng nhập": node dùng key, không mở trình duyệt. Key không lưu
     lại sau khi gửi cho node (node tự lưu trạng thái đăng nhập của nó).
2. Server đã ghép là `http://100.101.102.103:7878`, node đang chạy: `Api.open()` kết nối qua proxy
   SOCKS5 loopback của node (`tsnet.Server.Loopback()`, có mật khẩu), request tới OFA PC với peer IP
   là 100.88.1.7 của điện thoại. PC thấy một thiết bị tailnet bình thường.
3. Server là `http://may-ban.tail1234.ts.net:7878`, node đang chạy: tên được phân giải từ danh sách
   peer của node (`LocalClient.Status()` → `Peer[].DNSName` → `TailscaleIPs`), không dùng DNS hệ thống.
   Tên không có trong peer list: lỗi `NotPermitted` như hiện nay.
4. Công tắc tắt, hoặc chưa từng đăng nhập, hoặc máy không hỗ trợ: hành vi như hiện nay (DNS hệ
   thống, kết nối trực tiếp). Công tắc tắt thì node dừng.
5. Bật, đã từng đăng nhập, node chưa Running: `Api.checkPermitted` (điểm nghẽn duy nhất mọi request
   đi qua) gọi `Tailnet.ensureStarted()` và chờ Running chỉ khi node đang khởi động, tối đa 4 s
   (`NotificationActions` là BroadcastReceiver `goAsync`, ngân sách ~10 s gồm cả request). NeedsLogin
   (khoá hết hạn) lỗi ngay, không chờ. Hết giờ: lỗi "Tailscale tích hợp chưa sẵn sàng" (không im lặng
   đi đường hệ thống). Route đọc mỗi request, trước nhánh trả sớm của cache `checked`; chờ không giữ
   lock của Api. Lỗi NotReady ném trong `beforeSend` phải được tính là "chưa gửi" để lệnh ghi vào
   Outbox như khi mất mạng (có test). Nhờ vậy mọi điểm vào lạnh
   (`NotificationActions.kt:350`, `Share.kt`, `WakeUi.kt`, widget, `OfaTileService`, `BootReceiver`)
   đều tự khởi động node. Chưa từng đăng nhập thì là Direct (hành vi 4), không lỗi.
6. Màn Browser: WebView dùng proxy của node cho host tailnet (androidx.webkit `ProxyController`),
   trang dev server và WebSocket HMR chạy được. Thoát màn Browser thì gỡ proxy override.
7. "Đăng xuất": node logout, xoá thư mục trạng thái, trạng thái về "chưa đăng nhập".
8. Process bị Android giết rồi mở lại: node khởi động lại từ trạng thái đã lưu (ở request đầu tiên
   hoặc khi mở Cài đặt), không cần đăng nhập lại.
9. Khoá node hết hạn (mặc định 180 ngày, hoặc admin thu hồi): node về NeedsLogin. Cài đặt hiện
   "Cần đăng nhập lại", request báo NotReady với lời nhắc đăng nhập lại; BubbleService hiện một thông
   báo (một lần cho mỗi lần hết hạn) mở thẳng mục Tailscale trong Cài đặt.

## File, module bị chạm

Mới:
- `android/tailnet/go.mod`, `android/tailnet/tailnet.go`: package Go `tailnet` cho gomobile.
  API xuất ra (kiểu gomobile-được: string, bool, int, error, interface):
  - `type Listener interface { OnState(state string); OnLoginURL(url string) }`
  - `Start(dir, hostname, authKey string, l Listener) error`: tạo `tsnet.Server{Dir, Hostname,
    AuthKey, Ephemeral: false, UserLogf: nil}`, gọi `Start()`, `Loopback()`, theo dõi
    `LocalClient.WatchIPNBus` để gọi `OnState` (NeedsLogin, Starting, Running, Stopped) và
    `OnLoginURL`.
  - `ProxyAddr() string` (`127.0.0.1:port`), `ProxyUser() string` (`"tsnet"`), `ProxyPass() string`.
  - `Resolve(name string) string`: IP tailnet của peer theo DNSName (bỏ dấu `.` cuối, so sánh không
    phân biệt hoa thường, cũng nhận tên ngắn trước dấu `.` đầu), rỗng nếu không thấy.
  - `SelfIP() string`, `Stop()`, `Logout() error`.
  - `tailnet_test.go`: test hàm khớp tên thuần (không cần mạng).
- `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/Tailnet.kt`: object `Tailnet`
  bọc AAR: trạng thái (StateFlow), start/stop/logout, `route(host): Route` (Direct | Proxy | NotReady),
  cài `java.net.Authenticator` chỉ trả mật khẩu khi `requestingHost == 127.0.0.1` và đúng cổng proxy.
- `TailnetSettings.kt` (Compose): mục Cài đặt (công tắc, trạng thái, nút, ô auth key).
- Test: `android/app/src/test/.../TailnetRouteTest.kt` cho hàm `route` thuần.

Sửa:
- `Api.kt` `checkPermitted()` (dòng ~841): khi route là Proxy và `host` không phải IP literal, lấy
  địa chỉ qua `Tailnet.resolve`. `open()` (dòng ~867): `openConnection(proxy)` khi route Proxy.
- `Browser.kt` (~dòng 282): đặt `ProxyController.setProxyOverride` trước `loadUrl` khi route Proxy,
  `clearProxyOverride` khi đóng.
- Khởi động node: chỉ ở `Api.checkPermitted` (hành vi 5) và khi mở mục Cài đặt. Không rải
  `ensureStarted` ở `MainActivity`/`BubbleService`.
- `BubbleService.kt`: thông báo "cần đăng nhập lại" (hành vi 9).
- `Settings.kt` / `SettingsSheet.kt`: gắn mục mới; lưu công tắc cạnh các pref sẵn có.
- `Connect.kt` (`tailscale_note`): đổi chữ hướng dẫn, nêu đăng nhập trong app.
- `res/values*/strings.xml`: chuỗi mới.
- `android/app/build.gradle.kts`: `implementation(files("libs/tailnet.aar"))`, `androidx.webkit`
  (qua version catalog `gradle/libs.versions.toml`). Không thêm `abiFilters`.
- AndroidManifest / backup rules: loại `files/tailscale` khỏi backup và device transfer, để khoá
  node không bị chép sang máy khác.
- `justfile`: recipe `android-tailnet` (cài gomobile ở phiên bản pin nếu thiếu, `gomobile bind
  -target android/arm64 -androidapi 26 -o android/app/libs/tailnet.aar ./android/tailnet`);
  `apk` phụ thuộc recipe này.
- `.gitignore`: `android/app/libs/tailnet.aar`.
- `android/README.md`: mục Tailscale tích hợp; NOTICE/third-party của Android: thêm tailscale.com
  (BSD-3-Clause) và các module Go kéo theo.

## Rủi ro

- `tsnet` có chạy được trên Android không: Android 11+ chặn netlink (`RTM_GETLINK`), Go
  `net.Interfaces()` lỗi; app Tailscale chính thức đưa danh sách interface (và DNS) từ Java vào Go
  (tên hook, có thể là `netmon.RegisterInterfaceGetter`, phải kiểm lại trong mã
  `tailscale/tailscale-android` ở phiên bản tailscale.com được pin). Có thể phải thêm callback
  Kotlin → Go vào API gomobile. Là mục đầu tiên của spike P0, thử trên máy thật.

- Bảo mật proxy loopback: app khác trên điện thoại có thể nối vào cổng loopback. SOCKS5 của
  `Loopback()` đòi mật khẩu ngẫu nhiên nên an toàn. WebView (Chromium) không hỗ trợ SOCKS có mật
  khẩu: cần spike P0 (xem Q2). Không được mở proxy không mật khẩu ra loopback.
- `Authenticator.setDefault` là toàn cục: phải chỉ trả mật khẩu cho đúng host/cổng proxy, nếu không
  có thể lộ cho server khác hỏi xác thực.
- Android `HttpURLConnection` (okhttp nội bộ) với `Proxy.Type.SOCKS`: cần xác nhận hỗ trợ SOCKS5
  username/password (spike P0).
- Kích thước APK: +15-25 MB cho arm64 (ước lượng, đo ở P0).
- Pin và nền: node giữ kết nối DERP/WireGuard khi app chạy nền. Chỉ chạy khi công tắc bật và đã đăng
  nhập; dừng khi tắt.
- Mỗi điện thoại là một thiết bị mới trong tailnet; ACL của tailnet phải cho nó tới máy tính.
  Chỉ ghi vào README, không xử lý trong code.
- Build: thêm Go + gomobile vào bản build APK local. Không có CI nên chỉ build trên máy này.
- Tương thích dữ liệu: không đổi format dữ liệu cũ; pref mới có giá trị mặc định.
- Nền tảng: chỉ Android. PC không đổi.

## Kiểm thử

- `go test ./android/tailnet/...`: khớp tên peer.
- `./gradlew testDebugUnitTest`: `TailnetRouteTest` (bật/tắt, trạng thái, IP tailnet/LAN/tên),
  test sẵn có của `Address.kt`.
- `just apk` build được; `unzip -l` APK có `lib/arm64-v8a/libgojni.so`, ghi kích thước APK trước/sau.
- Emulator x86_64: mục Tailscale hiện "không hỗ trợ trên máy này", phần còn lại của app vẫn chạy.
- Thử tay trên điện thoại thật, gỡ/tắt app Tailscale: đăng nhập bằng link, bằng auth key; ghép máy;
  terminal; thông báo nền khi app ở nền; màn Browser mở dev server có HMR; tắt công tắc khi app
  Tailscale bật vẫn chạy; đăng xuất; giết app và mở lại.

## Câu hỏi mở

- Q1. Đã chốt: chưa từng đăng nhập → Direct; đã đăng nhập nhưng chưa Running → chờ 10 s rồi lỗi.
- Q2. WebView qua proxy có mật khẩu: Chromium WebView có gọi `onReceivedHttpAuthRequest` cho 407
  của proxy HTTP không? Mặc định: spike P0. Go phía app chạy thêm proxy HTTP CONNECT trên loopback
  (proxy chuyển tiếp HTTP + CONNECT, đòi Basic auth, chỉ cho đích là IP tailnet), WebView trả mật khẩu qua `onReceivedHttpAuthRequest`
  khi `host` là proxy. Mốc so sánh: với app Tailscale VPN như hiện nay, mọi app trên điện thoại đều
  tới được tailnet. Spike thất bại thì phương án hẹp hơn mốc đó: chỉ khi màn Browser đang mở, chạy
  forwarder loopback tới đúng một đích (IP máy tính + cổng đang share), đóng khi rời màn. Hỏi user
  chọn trước khi làm.
- Q3. Android `HttpURLConnection` có làm SOCKS5 auth không? Mặc định: spike P0. Không được thì dùng
  cùng proxy HTTP có Basic auth của Q2 (header `Proxy-Authorization`).
- Q4. Tên máy trong tailnet: `ofa-<Build.MODEL đã chuẩn hoá>`. Mặc định như vậy.

## Spike P0 (trước mọi phase, trên điện thoại thật qua adb)

Cần user cắm điện thoại (adb) và cho phép build local. Thứ tự, dừng ngay khi một mục thất bại:
1. AAR tối thiểu: `tsnet` khởi động trên Android 11+, lấy được login URL, đạt Running (kèm hook
   interface/DNS nếu cần). Đo APK tăng bao nhiêu.
2. `HttpURLConnection` qua SOCKS5 có mật khẩu tới OFA PC (Q3).
3. WebView qua proxy HTTP có Basic auth (Q2): proxy chuyển tiếp đầy đủ, vì OFA phục vụ HTTP thường nên
   WebView gửi `GET http://…` dạng URI tuyệt đối tới proxy, chỉ WebSocket mới dùng CONNECT. Thử cả hai.
Kết quả ghi vào file này rồi mới chia phase.

### Kết quả P0 (2026-12-22, chỉ đọc mã nguồn và build; chưa chạy trên điện thoại)

User quyết định không thử trên máy thật ở bước này; user tự thử APK cuối. Mọi mục dưới đây là đọc mã
nguồn và build được, không phải kiểm chứng lúc chạy.

Pin: `tailscale.com v1.106.7` (bản stable mới nhất), `golang.org/x/mobile v0.0.0-20261210021432-8278c22f72ca`,
Go 1.27.5, NDK 30.0.16248370. Mã tham chiếu `tailscale/tailscale-android` ở commit `e2465cc6` (2026-12-18).

1. Interface/DNS trên Android 11+.
   - App chính thức: `netmon.RegisterInterfaceGetter(a.getInterfaces)` (`libtailscale/tailscale.go:43`), Kotlin
     `getInterfacesAsJson()` (`android/src/main/java/com/tailscale/ipn/App.kt:390`) parse bằng
     `libtailscale/ifaceparse`, gói này nằm trong module tailscale-android (đòi `tailscale.com v1.107.0-pre`), không dùng được.
   - `tailscale.com v1.106.7` có sẵn `feature/androidbin`: hook `netmon.HookInterfacesFallback`
     (`net/netmon/state.go:829-860`) trả một interface tổng hợp từ địa chỉ nguồn mà kernel chọn cho UDP ra ngoài.
     Tài liệu gói ghi rõ app tsnet bật bằng blank import (`feature/androidbin/androidbin.go:34-36`), build tag
     `linux || android` (`register.go`). Đã chọn cách này: `_ "tailscale.com/feature/androidbin"`, không cần
     callback Kotlin → Go cho interface.
   - Đổi mạng: netmon trên Android chỉ poll 10 phút một lần và chờ app báo (`net/netmon/polling.go:59-66`).
     App báo qua `srv.Sys().NetMon.GetOK()` → `InjectEvent()` (tsnet truyền `SetSubsystem: sys.Set`,
     `tsnet/tsnet.go:933`; engine đăng ký netMon ở `wgengine/userspace.go:604`), gọi từ
     `ConnectivityManager.registerDefaultNetworkCallback` của `Tailnet.kt` trong suốt thời gian node chạy.
   - DNS: gomobile build có cgo, Go trên Android dùng resolver cgo (bionic `getaddrinfo`), xem tài liệu
     `feature/androiddns/androiddns.go` và golang/go#10714. androidbin cũng kéo androiddns.
2. `Loopback()` (`tsnet/tsnet.go:493-571`): SOCKS5 user `tsnet`, mật khẩu ngẫu nhiên, cùng cổng còn phục vụ
   LocalAPI (có mật khẩu). Không có proxy HTTP (`TODO` ở `tsnet.go:533`).
3. Q3, `HttpURLConnection` với SOCKS5 có mật khẩu: có, theo mã nguồn AOSP. okhttp nội bộ tạo `new Socket(proxy)`
   (`external/okhttp/.../internal/io/RealConnection.java:111`) với địa chỉ chưa phân giải
   (`.../internal/http/RouteSelector.java:171-172`); `libcore/ojluni/.../java/net/SocksSocketImpl.java:154-165`
   làm USER_PASSW qua `Authenticator.requestPasswordAuthentication(..., "SOCKS5", ...)`.
   **Quyết định khác plan:** Api vẫn đi qua proxy HTTP có Basic auth của app (phương án dự phòng của Q3), không
   dùng SOCKS5: một proxy duy nhất cho Api và WebView, không cần `java.net.Authenticator` toàn cục, không gọi
   `Loopback()` (nên LocalAPI không mở trên loopback). `HttpURLConnectionImpl.setRequestProperty`
   (`okhttp-urlconnection/.../HttpURLConnectionImpl.java:541-563`) gửi nguyên `Proxy-Authorization`, và
   `RequestLine.java:37-38` gửi URI tuyệt đối khi qua proxy HTTP.
4. Q2, WebView với proxy đòi mật khẩu: có, theo mã nguồn Chromium. `AwContentBrowserClient::CreateLoginDelegate`
   (`android_webview/browser/aw_content_browser_client.cc`, khoảng dòng 1022-1041) tạo `AwHttpAuthHandler` cho mọi
   challenge trừ request `do_not_prompt_for_login`; `AwHttpAuthHandler` lấy `auth_info.challenger.host()` mà không
   phân biệt `is_proxy` (`aw_http_auth_handler.cc:31`), nên `onReceivedHttpAuthRequest` nhận host là
   `127.0.0.1`. `do_not_prompt_for_login` chỉ là cờ của request riêng
   (`content/browser/storage_partition_impl.cc:2144-2157`). Callback không có cổng, nên proxy gửi realm ngẫu nhiên
   mỗi lần khởi động và app chỉ trả mật khẩu khi host và realm khớp. WebSocket: Chromium luôn dùng CONNECT qua
   proxy; challenge đi qua `auth_handler_` (`services/network/websocket.cc:544-562`) và mật khẩu proxy đã có trong
   HttpAuthCache sau lần tải trang. Chưa kiểm trên máy: HMR WebSocket là mục cần user thử.
   `ProxyController.setProxyOverride` bất đồng bộ nên `loadUrl` nằm trong listener; có
   `PROXY_OVERRIDE_REVERSE_BYPASS` thì chỉ host của trang đi qua node (font, CDN đi mạng điện thoại).
5. Kích thước (đo trên máy này): AAR 8.3 MB, `libgojni.so` arm64 22.2 MB (đã `-s -w`, lưu không nén trong APK).
   Debug APK 27,559,830 → 49,900,280 byte; release APK 4,663,098 → 26,888,874 byte (+22.2 MB). Nếu bật
   `packaging.jniLibs.useLegacyPackaging = true` thì thư viện được nén (~7.9 MB) nhưng giải nén khi cài; chưa bật.
6. Trang 16 KB: `llvm-readelf -l libgojni.so` cho LOAD align `0x4000` với NDK 30.
7. R8: AAR của gomobile mang `proguard.txt` giữ `go.**` và `<javapkg>.**`. Với `-javapkg io.github.thangvofastboy.ofa`
   quy tắc đó giữ nguyên toàn bộ app, nên javapkg là `io.github.thangvofastboy.ofa.gomobile`. `mapping.txt` bản
   release xác nhận lớp gomobile giữ tên, lớp app vẫn bị đổi tên (`Api -> wn`).
8. Thay đổi nhỏ khác so với plan: proxy trả `X-Ofa-Not-Sent` khi không tới được máy tính, để Api coi đó là
   `NotSent` (Outbox giữ lệnh) như khi kết nối trực tiếp thất bại. Thông báo "cần đăng nhập lại" do `Tailnet.kt`
   đăng (không phụ thuộc BubbleService) và mở app, không mở thẳng mục Cài đặt (cần sửa `Home.kt`/`HubScreen.kt`).
   tsnet chỉ tự xin login URL lúc `Start` (`tsnet.go:1044-1049`); khoá hết hạn khi node đang chạy thì node nằm ở
   NeedsLogin không có URL. Go xuất thêm `Login()` (`LocalClient.StartLoginInteractive`): nút Đăng nhập gọi nó khi
   node đang chạy, và request đầu tiên thấy NeedsLogin sau 4 s chờ gọi một lần. Lệnh ghi (`Connection: close`) đi
   qua kết nối mới tới máy tính, không dùng kết nối trong pool, để máy tính tắt thì lỗi ở bước kết nối và được xếp
   hàng lại.
9. Kiểm chứng đã chạy: `go test ./...` (tên peer, proxy: 407, chỉ tailnet, SSE, CONNECT, `X-Ofa-Not-Sent`, kết nối
   mới cho lệnh ghi); `TAILNET_LIVE=1 go test -run Live` khởi động node thật trên máy Linux này (không đăng nhập,
   không tạo thiết bị): nhận login URL, proxy đòi mật khẩu, Stop/Start lại, Logout xoá thư mục. Với `-race` test
   live báo một data race nằm trong `tailscale.com/net/dnscache` (mã upstream, không có frame của gói này).
   Chưa kiểm trên điện thoại: fallback interface của androidbin trên Android 11+, 407 của WebView (cả WebSocket),
   báo đổi mạng, chạy nền, đăng nhập lại khi khoá hết hạn.

## As built (deviations from the plan above)

- One loopback HTTP forward proxy with Basic auth (random password and realm per start) serves both
  the API (`HttpURLConnection` with `Proxy.Type.HTTP`) and the WebView, instead of SOCKS5 plus a
  global `Authenticator`. It dials only tailnet peers (not Quad100, not the node itself) and strips a
  backend's `X-Ofa-Not-Sent`; the phone trusts that header only on a 502 of a request it sent through
  the node.
- The WebView sends loopback through the node too (`removeImplicitRules`, loopback in the reversed
  list) and refuses loopback in `shouldInterceptRequest`, so no server on the phone can ask for the
  proxy's realm.
- Short peer names resolve only within the node's own MagicDNS suffix and only when unique.
- `OfaApp` (Application) gives every cold entry point a context; a Settings > Network section.
- The node's library is stored compressed (`useLegacyPackaging`): release APK ~12.5 MB (was ~4.7 MB).
- Every Gradle task needs `android/app/libs/tailnet.aar`: run `just android-tailnet` (Go, NDK r28+,
  network for Go modules) first; `just apk` does.

## Device checks owed

- Node starts on Android 11+, link login and auth-key login reach Running, re-login after expiry.
- API, terminal stream and notifications through the node with the Tailscale app off/uninstalled.
- Browser page over the node, including a dev server with HMR WebSockets.
- Switch off / never logged in: the app behaves exactly as before; x86_64 emulator shows "not supported".
