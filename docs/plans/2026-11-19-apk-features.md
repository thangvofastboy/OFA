Status: roadmap 2026-11-19 (advisor round 1 applied). Only F0 + F1 get a step-3 task table now; each later
feature is planned in detail when its turn comes, against the code as it is then.
Path: full

# APK: 12 tính năng mới cho app điện thoại (roadmap)

Mỗi tính năng là một PR riêng, merge được độc lập. Thứ tự theo phụ thuộc và giá trị: nền tảng dùng chung
trước, rồi các tính năng dùng hằng ngày, cuối cùng là các tính năng cần phần cứng/module mới.

Code Android: `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/` (gọi tắt `A/`).
Server: `crates/ofa/src/remote/` (gọi tắt `R/`). API hiện có ghi trong `docs/remote.md`.

## Điều kiện tiên quyết (không thuộc plan này, phải xong trước P1)

Đợt audit 2026-11-19 tìm thấy 2 lỗi bảo mật mức cao ở `R/`: tắt remote không cắt kết nối đang mở
(`pump.rs:491`, `http.rs:443`, `stream.rs:114`) và thu hồi điện thoại không ngắt feed (`api.rs:348`);
cùng lockout toàn cục cho phép máy lạ khoá mọi điện thoại (`api.rs:276`) và job hết giờ vẫn chạy
(`pump.rs:131`). Các tính năng dưới đây thêm route và feed nền, nên chúng chỉ bắt đầu sau khi bốn lỗi đó
được sửa và có test. Theo dõi trong plan sửa lỗi audit.

## Nguyên tắc chung

- Mọi route mới cần device token như route cũ (`api.rs:412`); route chạm terminal đi qua `terminal_gate`;
  route duyệt đi qua `allow_approve`.
- Hành động phá huỷ hoặc ra ngoài (kill tiến trình, dọn rác, merge PR) không bao giờ chạy thẳng từ điện
  thoại: server mở hộp thoại của app desktop, người ở máy xác nhận (AGENTS.md: Command Line). Điện thoại
  chỉ nhận "đã gửi yêu cầu, chờ xác nhận trên máy".
- Phản hồi có giới hạn kích thước (danh sách cắt ở N mục, chuỗi cắt độ dài), như các route hiện có.
- Không thêm Room/DataStore khi SharedPreferences đủ; không thêm dependency nếu không có nhu cầu cụ thể.
- Thay đổi server nào cũng thêm vào `docs/remote.md`; app desktop cũ trả 404 thì APK hiện
  `needs_update` ("This needs a newer OFA on the computer") như đang làm.
- Mỗi tính năng có test: Kotlin unit test cho logic thuần (parse, gộp, hàng đợi), Rust test cho route mới
  trong `R/tests/<feature>.rs` (file mới, theo AGENTS.md).

---

## F0. Nền tảng: theo dõi nhiều máy trong nền (dùng cho F1, F2, F3)

Hiện `BubbleService.watch()` (`A/BubbleService.kt:106-141`) chỉ poll `Store.last()` mỗi 30 s.

- Tách logic poll thành `A/Watcher.kt`: với mỗi `Server` trong `Store.load()`, giữ một `Api`, poll
  `agents()` + `queue()`; kết quả gộp thành `Fleet(servers: List<ServerState>)` với
  `ServerState(server, agents, queue, error, at)`.
- Giữ nguyên các cổng đã có: chỉ chạy khi màn hình bật và app không ở trước; backoff tới 10 phút khi lỗi;
  mỗi máy backoff riêng.
- Parse JSON (`toAgents`, `toProposals`) chuyển vào khối IO (audit Android: đang chạy trên Main,
  `Api.kt:165-169`).
- Dừng vòng lặp khi nhận `ACTION_SCREEN_OFF` thay vì thức mỗi 30 s để kiểm tra `isInteractive`.
- Kết quả lưu vào một `StateFlow<Fleet>` trong process và ghi kèm ra SharedPreferences "fleet" (bản
  chụp cuối + thời điểm), vì widget phải hiện được sau khi process chết hoặc khi bubble service tắt; widget
  hiện tuổi dữ liệu ("5 phút trước").
- 401 (token bị thu hồi) dừng hẳn việc poll máy đó và đánh dấu cần ghép lại; không backoff rồi thử lại,
  vì token sai lặp lại làm server khoá mọi điện thoại.

Test: gộp trạng thái nhiều máy, backoff độc lập (logic thuần, không mạng).

## F1. Duyệt và trả lời ngay trên thông báo

Đã kiểm code: `Api.decide` / `/api/decide` duyệt *proposal của company/autopilot*
(`R/api.rs:117` "waiting proposals of the active company"), không phải agent đang chờ quyền theo pane.
Vì vậy hai loại thông báo:

- Proposal mới trong queue → thông báo có **Duyệt** / **Từ chối** (gọi `decide`).
- Agent bị "blocked" (chờ người, theo pane) → thông báo có **Trả lời** (RemoteInput) và **Mở**; không có
  nút duyệt.

- `A/BubbleService.kt` `alert()` (164-173): thêm `Notification.Action` với `PendingIntent` tới một
  `BroadcastReceiver` mới (`A/NotificationActions.kt`, không exported).
- Duyệt/từ chối gọi `Api.decide(id, approve)` (`A/Api.kt:182`, đã có, chưa ai dùng trong service).
  Chỉ hiện nút khi overview báo `approve` được bật; không thì chỉ mở app.
- Trả lời: `RemoteInput` → trước khi gõ, gọi lại `/api/agents` và chỉ gửi nếu pane đó vẫn là agent đang
  blocked (cùng `paneId`, cùng trạng thái); không thì báo "Agent đã đổi trạng thái" và mở app. Rồi
  `Api.typeInto(paneId, Input.Text, secret)` + Enter. Lọc ký tự điều khiển trước khi gửi (server từ chối
  chúng, `R/terminal.rs:226`). Cần terminal secret: nếu máy yêu cầu secret (chỉ sống trong RAM) thì
  không hiện nút Trả lời, chỉ Mở.
- Android < 12 không có `setAuthenticationRequired`: khi khoá app bật thì ẩn mọi nút hành động.
- Mỗi proposal một thông báo (id ổn định từ proposal id), gộp theo máy bằng `setGroup`.
- `setVisibility(VISIBILITY_PRIVATE)` + `setPublicVersion` ("Agent cần bạn"); khi khoá app bật, nút
  Duyệt yêu cầu mở khoá (`setAuthenticationRequired(true)` trên Android 12+).
- Sau khi bấm: cập nhật thông báo thành "Đã duyệt" rồi tự huỷ; lỗi → thông báo lỗi ngắn.

Server: không đổi. Rủi ro: duyệt hai lần khi mạng chập chờn — chờ lỗi `pump.rs:131` được sửa (tiên quyết).
Test: ánh xạ proposal → action/intent extras; quyết định ẩn nút khi thiếu `approve` hoặc cần secret.

## F2. Widget màn hình chính

Hành vi: widget 2×2 / 4×2: mỗi máy một dòng "Office ● 3 đang chạy · 1 chờ · 2 xong", dòng "chờ" màu cam.
Chạm dòng → mở thẳng máy đó, tab Agents, cuộn tới agent đang chờ (phần cuộn tới agent đang chờ: hoãn, chưa làm).

- Dependency mới: `androidx.glance:glance-appwidget` (Compose cho widget; app đã dùng Compose).
  Version vào `gradle/libs.versions.toml`.
- `A/widget/FleetWidget.kt` (GlanceAppWidget) + receiver trong manifest (exported theo yêu cầu của
  AppWidget, chỉ nhận `APPWIDGET_UPDATE`).
- Dữ liệu từ `Fleet` (F0). Cập nhật khi Watcher có kết quả mới; không tự poll riêng (`updatePeriodMillis=0`).
- Deep link: intent tới `MainActivity` với extra `origin` + `tab=agents`; `MainActivity` đọc extra
  trong `onCreate`/`onNewIntent` chọn `Route.Home(server)`.
- Không hiện tên agent khi khoá app bật (widget nằm ngoài khoá) — chỉ số đếm.

Test: định dạng dòng widget từ `Fleet`; xử lý deep link chọn đúng server.

## F3. Gộp agent của mọi máy

Hành vi: màn danh sách máy (`ServersScreen`) có thêm thẻ trên cùng "Tất cả agent": danh sách gộp nhóm
theo trạng thái (Chờ / Đang chạy / Xong) với nhãn máy (alias). Chạm agent → mở máy đó, focus pane.

- `A/Connect.kt` `ServersScreen`: thêm mục; màn mới `A/Fleet.kt`.
- Khi app ở trước, dùng SSE `/api/stream` của từng máy? Quá nặng với nhiều máy. Mặc định: poll
  `/api/agents` mỗi 5 s cho mọi máy khi màn này đang mở (dừng khi rời màn), dùng chung code của F0.
- Focus agent: `Api.focus(target)` có sẵn (route `/api/terminal/focus`).

Test: gộp và sắp xếp agent nhiều máy; máy lỗi hiện dòng "không kết nối được" mà không làm mất máy khác.

## F4. Chia sẻ từ app khác vào agent

Hành vi: ở Chrome chọn Share → OFA → chọn máy (nếu nhiều) và agent → text/link gửi vào ô prompt của
agent đó (không tự Enter, mặc định); ảnh gửi như "Send image" hiện có.

- Manifest: `ShareActivity` mới (`A/Share.kt`), exported, intent filter `ACTION_SEND` với `text/plain`
  và `image/*`. Không nhận `SEND_MULTIPLE` ở bản đầu.
- Text: `Api.typeInto(paneId, Input.Text(text.clip(MAX_TEXT)), secret)`; ảnh: dùng lại `shrink` +
  `api.sendImage` (`A/Terminal.kt:887-924`).
- Cần terminal secret nếu máy đòi: hiện `SecretForm` có sẵn.
- Khoá app: ShareActivity đi qua `Locked { }` như MainActivity.
- Intent từ app khác là dữ liệu không tin cậy: giới hạn độ dài text (server nhận ≤ 256 ký tự mỗi lần,
  `MAX_TEXT`; text dài gửi thành nhiều lần), bỏ ký tự điều khiển kể cả xuống dòng (server từ chối chúng,
  nên một trang web chia sẻ vào không thể tự nhấn Enter), chỉ đọc URI qua ContentResolver, giới hạn kích
  thước như `MAX_UPLOAD`.

- Agent đang `blocked` không nhận chia sẻ: text gõ vào là phím trả lời menu của nó. APK hỏi lại
  `/api/agents` trước mỗi đoạn gõ và dừng (giữ số đoạn đã gõ để tiếp tục) nếu agent vừa bị chặn.
  Giới hạn đã biết: phát hiện `blocked` của daemon trễ so với màn hình, nên giữa hai lần hỏi vẫn có
  khe hở nhỏ; chỉ từ chối phía server (route `terminal/input` từ chối khi pane đang `blocked`) mới đóng
  hẳn khe này.

Test: chọn đích (một máy/nhiều máy), cắt text, từ chối MIME không hỗ trợ.

## F5. Pull request và CI

Hành vi: tab Overview có thẻ "PR #123 · feat/x · ✓ 12 / ✗ 1 / ⏳ 2"; chạm → danh sách check, check lỗi
mở link log trong trình duyệt ngoài. Chỉ xem, không merge từ điện thoại (bản đầu).

- Server: `Op::PullRequest` mới trong `R/pump.rs`, đọc `pull_request::store::Store` (UI-thread global,
  `crates/ofa/src/pull_request/store.rs:48`) cho checkout đang focus (`Op::Checkout` đã có, `pump.rs:50`).
  Serializer cho `PullRequest` + `Check` có giới hạn (tối đa 50 check, chuỗi cắt). `status_check_rollup`
  đang private: thêm accessor `pub(crate)` đọc-only, không mở field.
- Route `GET /api/pr` (token). Thêm vào SSE stream? Không, bản đầu poll khi thẻ đang hiện (30 s).
- APK: model `PullRequestView` trong `A/Models.kt`, thẻ trong `A/Overview.kt`.

Test Rust: serialize có giới hạn, không có PR → `null`. Kotlin: parse.

## F6. Tình trạng máy tính

Hành vi: tab Overview có thẻ "CPU 34% · RAM 12/32 GB · Ổ đĩa 81%" (cảnh báo màu theo `CPU_WARN`,
`MEMORY_WARN`, `DISK_WARN`). Chỉ đọc. Nút "Dọn rác…" chỉ **gửi yêu cầu**: máy tính mở drawer dọn rác
(plan `2026-11-19-cleanup.md`) để người ở máy xác nhận. Không có kill tiến trình (bỏ khỏi plan:
`processes.rs` là theo pane, và đó là quyền mới cho điện thoại).

- Server: `GET /api/health` từ `system_load::latest()` của host local.
- `POST /api/cleanup/ask`: sau cờ mới `allow_cleanup_request` (mặc định tắt) trong ofa-remote.toml; chỉ mở
  drawer dọn rác trên desktop, một yêu cầu đang chờ tại một thời điểm, trả `{"asked": true}`.
- APK: thẻ trong Overview.

**Hoãn sang F6b:** `POST /api/cleanup/ask` và nút "Dọn rác…" không nằm trong F6; làm ở task F6b sau (chờ tính năng dọn rác desktop).

Phụ thuộc: nút dọn rác chờ tính năng dọn rác desktop. Test Rust: health có giới hạn; `ask` bị từ chối khi
cờ tắt, chỉ mở drawer, không xoá gì.

## F7. Hàng đợi prompt khi mất kết nối

Hành vi: gửi prompt khi offline → ô hiện "Đã xếp hàng (1)"; khi feed kết nối lại, prompt được gửi theo thứ
tự, mỗi cái báo "Đã gửi".

- `A/Outbox.kt`: SharedPreferences "outbox" per origin, tối đa 20 mục, mỗi mục ≤ 4 KiB, có `createdAt`;
  mục cũ hơn 24 h bị bỏ và báo cho user.
- Chỉ xếp hàng text prompt (không phím đặc biệt, không ảnh, không duyệt). Ghi pane đích lúc soạn; nếu pane
  không còn khi gửi → giữ lại và báo, không gửi vào pane khác.
- Chỉ xếp hàng khi request chưa rời điện thoại (lỗi kết nối/DNS trước khi gửi). Timeout khi đọc phản hồi
  thì KHÔNG xếp hàng: text có thể đã được gõ.
- Không tự gửi khi kết nối lại (pane id lặp lại sau khi daemon khởi động lại, nên vài giờ sau có thể gõ vào
  pane khác). Khi `offline` về null, hiện nút "Gửi hàng đợi (2)"; người dùng bấm thì mới gửi, kiểm tra pane
  đích vẫn là agent đó.
- Không tự thử lại khi server trả 4xx.

Test: giới hạn, hết hạn, thứ tự, pane biến mất.

## F8. Đọc to câu trả lời — SPIKE, chưa vào lộ trình

Hành vi: bật "Đọc to" trong Settings → khi agent đang focus chuyển từ "working" sang "done/idle", điện
thoại đọc đoạn trả lời cuối.

- Server chưa có văn bản trả lời sạch (chỉ có `Screen.ansi`). Thêm trường `last_reply` (≤ 2 KiB) vào
  agent khi nguồn có sẵn: đọc từ transcript Claude của session (`claude_status`/Claude line đã đọc session
  ở desktop — xác định chính xác ở bước 3). Không có nguồn → không có trường, APK ẩn tính năng.
- APK: `TextToSpeech` của Android, ngôn ngữ theo app; nút dừng trên thông báo phát.

Chưa có nguồn dữ liệu: đây là spike tìm nguồn trước khi plan. Mọi văn bản lấy từ transcript/terminal
phải nằm sau `terminal_gate`.

### F8 spike result (2026-11-20)

Khuyến nghị: **GO có điều kiện** — chỉ cho agent Claude Code (có `agent_session`), qua transcript. Không làm
bản dự phòng từ văn bản terminal.

**1. Desktop đã đọc transcript chưa?** Có, nhưng không lấy văn bản trả lời.
- `crates/ofa/src/claude_status.rs:114-134` (`read`): lấy transcript `*.jsonl` mới nhất dưới
  `~/.claude/projects/<dự án>/` (`newest_transcript`, `:137-157`, chỉ sâu một cấp), đọc đuôi 256 KiB
  (`TAIL`, `:18`; `last_reply` `:165-172`), tìm dòng `assistant` không phải sidechain. Chỉ lấy `model` và token
  context, chạy nền mỗi 5 s (`window/construct.rs:69-76`). "Mới nhất" là theo cả máy, không theo pane.
- `crates/ofa/src/cost/scan.rs:148-160` (`read`) + `cost/scan/claude.rs:43`: đọc tăng dần theo cursor
  (path, offset, mtime), giới hạn byte, dòng lỗi bị bỏ qua. Chỉ lấy `message.usage`.
- `teleport/sessions.rs:137-139` tìm đúng file bằng `"${CLAUDE_CONFIG_DIR:-$HOME/.claude}"/projects/*/<id>.jsonl`;
  `teleport/launch.rs:532` (`claude_project_dir`) tính tên thư mục dự án từ cwd.
- Chưa có chỗ nào trích `message.content` (khối `type:"text"`). Cần đọc thêm, nhưng cùng khuôn đọc đuôi có
  giới hạn của `claude_status.rs`.

**2. Nguồn chọn: transcript Claude theo session của pane.**
- Ánh xạ pane → session: JSON API của Herdr trả `agent_session {agent, kind: id|path, source, value}` cho từng
  pane (`teleport/snapshot.rs:76-99`; ví dụ `:266`). Giao thức nhị phân mà `/api/agents` đang dùng
  (`ClientShellAgent`, `herdr-protocol/src/wire.rs:419-435`) KHÔNG có session hay cwd, nên server phải gọi
  `pane.get` qua API socket như `remote/pane_attach.rs:135-165` đã làm cho `terminal_id`. Chưa kiểm chứng
  `pane.get` có trả `agent_session` (snapshot hiện lấy từ lệnh khác); đây là việc đầu tiên của bước vào lộ trình.
- `kind: id` → tìm `projects/*/<id>.jsonl` (như `sessions.rs:137`); `kind: path` → dùng đường dẫn, phải
  canonicalize và kiểm nằm trong `$CLAUDE_CONFIG_DIR/projects`. Agent không phải Claude: không có trường.
- Server: thêm `last_reply` (≤ 2 KiB, cắt ở ranh giới ký tự) và `reply_seq` vào JSON của từng agent
  (`autopilot/phone.rs:70-92`). Trường chỉ có khi `terminal_gate` qua (`api.rs:610`): nên làm route riêng
  `GET /api/agents/reply?pane_id=` qua gate (như `api/pane.rs`), KHÔNG nhét vào `/api/agents` vì feed này
  không qua gate. Đọc file ở luồng HTTP (như `profiles()` ở `pump.rs:182-200`), không ở UI thread; đọc đuôi
  ≤ 256 KiB, lấy các khối `text` của dòng assistant cuối cùng không sidechain sau lời nhắn user cuối, bỏ khối
  `tool_use`/`thinking`. Chuỗi trả về là dữ liệu không tin cậy: bỏ ký tự điều khiển.
- APK: khi `status` của agent đang focus đổi working → idle/done (`state_seq` tăng, `phone.rs:92`), gọi route
  trên một lần, rồi đọc. Bật/tắt trong Settings, mặc định tắt.

**3. Dự phòng: văn bản terminal bỏ ANSI.** Không đề xuất. `Screen.ansi` (`remote/terminal.rs:44-50`) là lưới
đã dựng, không phải luồng văn bản: lẫn khung hộp, thanh trạng thái, prompt, dòng spinner, diff, đường kẻ; câu
bị ngắt theo số cột; lịch sử cuộn không có. Đọc to sẽ đọc cả ký tự viền và tên tool. Bỏ ANSI không sửa được
các vấn đề này.

**4. Android.**
- `TextToSpeech` cần `Locale`; app đã có chọn ngôn ngữ (`A/Settings.kt:9-12,139`): dùng locale đó, nếu
  `isLanguageAvailable` trả thiếu thì báo và tắt tính năng thay vì đọc sai giọng. Văn bản trả lời có thể khác
  ngôn ngữ UI: đọc bằng locale của app, ghi rõ giới hạn.
- Nút dừng: hành động trên thông báo (`BubbleService.kt` đã là foreground service `specialUse`) gọi `stop()`;
  tự dừng khi mất audio focus, khi tắt tính năng, hoặc khi có lượt đọc mới. Hàng đợi tối đa một lượt.
- Pin: chỉ đọc khi màn hình sáng hoặc đang có kết nối feed; không giữ wake lock; 2 KiB ≈ 20-30 s đọc; engine
  được shutdown khi rảnh. Cần chống đọc lặp (nhớ `state_seq` đã đọc) và không đọc khi đang gọi điện.

**Rủi ro.**
- Đọc nội dung hội thoại ra loa có thể lộ thông tin ở nơi công cộng: mặc định tắt, cần bật chủ động.
- Định dạng transcript của Claude Code không có hợp đồng ổn định: phải bỏ qua dòng lạ, và tính năng ẩn khi
  parse hỏng (cùng nguyên tắc dòng không tin cậy ở `cost/scan.rs`).
- `kind: path` và id từ API là dữ liệu ngoài: không nối chuỗi vào đường dẫn khi chưa kiểm tra; chỉ cho id
  ký tự `[A-Za-z0-9-]`.
- Race: transcript ghi chậm hơn đổi trạng thái; có thể đọc câu trả lời cũ. Giải pháp: so `timestamp` dòng với
  thời điểm đổi trạng thái, thử lại tối đa 3 lần cách 500 ms.
- Phiên Claude nằm ở máy từ xa (teleport) thì không có file local: không có trường, APK ẩn nút.
- Thêm một lần gọi API socket mỗi lần agent xong, cần giới hạn tần suất.

**Việc còn mở trước khi vào lộ trình:** xác minh `agent_session` có ở `pane.get`/`pane.list`; xác nhận cấu
trúc `message.content` trên transcript thật; quyết định đọc cả khi màn hình tắt hay không.

## F9. Bố cục ngang / tablet

Hành vi: chiều rộng ≥ 840 dp → hai cột: danh sách agent trái, terminal phải; < 840 dp giữ như hiện tại.

- Dependency: `androidx.compose.material3.adaptive` (WindowSizeClass) hoặc tự đo `LocalConfiguration`
  (không thêm dependency, mặc định).
- `A/Home.kt`: khi rộng, render `AgentsTab` + `TerminalTab` cạnh nhau thay vì theo tab index.
- `configChanges` đã có orientation/screenSize, nên không bị tạo lại Activity.

Test: chọn bố cục theo chiều rộng (thuần).

## F10. Copy hoặc chụp màn terminal

Hành vi: menu Actions của terminal thêm **Copy toàn bộ** (text không ANSI) và **Chia sẻ ảnh** (PNG của
màn đang hiện).

- Text: từ `Frame.lines` (`A/Terminal.kt:229`).
- Ảnh: vẽ `Frame` lên `Bitmap` bằng `GraphicsLayer.toImageBitmap()` của Compose, ghi vào cache dir, chia
  sẻ qua `FileProvider` (provider mới trong manifest, không exported, chỉ thư mục cache con).
- Màn đang ẩn ô input (hideInput) thì copy đúng những gì đang hiện.

Test: text từ frame bỏ hàng ẩn; tên file và dọn file cũ trong cache.

## F11. Wake-on-LAN

Hành vi: máy không kết nối được → thẻ máy có nút "Đánh thức" → gửi magic packet → chờ tối đa 60 s, kết
nối lại.

- Server: khi ghép đôi, trả thêm `device.wake: {mac, broadcast}` của interface đang bind (đọc từ
  `/sys/class/net/<if>/address` trên Linux, `getifaddrs` trên macOS; Windows: không có, bỏ qua). Lưu vào
  `Server.wake` trên điện thoại (thêm field như `alias`, tương thích ngược).
- Máy đã ghép trước đây: thêm `GET /api/wake-info` để lấy khi còn online.
- APK: gửi UDP broadcast 102 byte tới cổng 9 trên mạng hiện tại (`A/Wake.kt`). Chỉ hoạt động trong cùng
  LAN; qua Tailscale thì không (nói rõ trên UI).

Rủi ro: MAC là dữ liệu thiết bị → chỉ trả cho điện thoại đã ghép. Test: dựng magic packet; parse MAC.

## F12. Đồng hồ Wear OS

Hành vi: đồng hồ rung khi agent chờ, hiện nút Duyệt/Từ chối.

- Bản đầu không cần module Wear: thông báo của F1 tự đồng bộ sang Wear OS kèm action
  (`WearableExtender` để nút hiện đúng). Đây là toàn bộ F12 bản đầu.
- Module `:wear` riêng (tile, app độc lập) để sau, chỉ khi user muốn.

Test: action có `WearableExtender`.

---

## Thứ tự PR đề xuất

1. F0 nền tảng theo dõi nhiều máy
2. F1 thông báo có nút (+ F12 bản đầu, cùng PR)
3. F4 share target
4. F2 widget
5. F3 gộp agent
6. F10 copy/chụp terminal
7. F7 hàng đợi offline
8. F9 bố cục tablet
9. F5 PR/CI (cần server)
10. F6 tình trạng máy (cần server; nút dọn rác chờ tính năng dọn rác desktop)
11. F11 Wake-on-LAN (cần server)
12. F8 đọc to: spike tìm nguồn văn bản trước, chưa lên lịch

## Rủi ro chung

- Pin: F0/F2/F3 thêm poll nền cho nhiều máy. Giữ cổng màn hình bật/app không ở trước, backoff, và chỉ một
  Watcher cho mọi tính năng.
- Bảo mật: thông báo và widget nằm ngoài khoá app → không lộ tên agent khi khoá bật; action duyệt yêu cầu mở
  khoá. Share target nhận dữ liệu không tin cậy → giới hạn kích thước.
- Tương thích: APK mới với desktop cũ → route mới 404 → ẩn thẻ hoặc hiện `needs_update`.
- File size limit 1000 dòng: `Terminal.kt` (~970 dòng) và `Home.kt` (~664) gần giới hạn → tính năng mới
  vào file mới, không nhồi vào hai file này.

## Kiểm thử chung

- `cd android && ./gradlew testDebugUnitTest assembleDebug` cho mỗi PR.
- Rust: `cargo test -p ofa --locked remote::` cho PR có server; trước handoff `just ci`.
- Thử tay trên điện thoại thật cho F1, F2, F4, F9, F11 (thông báo, widget, share, xoay máy, UDP).

## Câu hỏi mở

1. F1: nút Trả lời có tự nhấn Enter sau khi gõ không? Mặc định: có (giống gửi prompt).
2. F4: text chia sẻ có tự gửi (Enter) không? Mặc định: không, chỉ điền vào ô prompt.
3. F8: nguồn văn bản trả lời. Mặc định: transcript session Claude nếu desktop đã đọc được; nếu không, 20
   dòng cuối terminal.
4. F12: có cần app Wear riêng không? Mặc định: không, dùng thông báo đồng bộ.
5. F11: khi server bind Tailscale thì không có MAC của LAN; Wake-on-LAN chỉ cho máy bind LAN. Mặc định:
   ẩn nút với máy đó.

## Phases (bước 3, chỉ F0 + F1)

Mỗi phase build được, `./gradlew testDebugUnitTest assembleDebug` xanh, merge riêng được. Server không đổi.

### P1 — F0 Watcher nhiều máy (nền tảng)

| Task | File | Việc | Xong khi | Độ khó / nghiêm trọng | Làm | Review |
|---|---|---|---|---|---|---|
| P1.T1 (Base: d0acd6be) | `A/Watcher.kt` (mới), `A/test/.../WatcherTest.kt` (mới) | Logic thuần: `Fleet`, `ServerState`, backoff mỗi máy (tối đa 10 phút), 401 → `refused` dừng hẳn máy đó; hàm `next(fleet, results, now)` không mạng | `WatcherTest` xanh: gộp nhiều máy, backoff độc lập, 401 dừng không thử lại | logic mới / nghiêm trọng (token, lockout server) | opus high | opus high + advisor |
| P1.T2 | `A/BubbleService.kt` (vòng `watch` 106-141), `A/Api.kt` (parse ngoài Main đã xong ở 656038aa) | Thay `watch()` một máy bằng vòng Watcher cho mọi `Store.load()`; giữ cổng màn hình bật + app không ở trước; dừng khi `ACTION_SCREEN_OFF` (receiver) thay vì thức 30 s để kiểm `isInteractive` | build xanh; thử tay: 2 máy, tắt một máy → máy kia vẫn báo; màn hình tắt → không có request | pattern có sẵn / nghiêm trọng (dịch vụ nền) | opus medium | opus high |
| P1.T3 | `A/Watcher.kt` (hoặc `A/FleetSnapshot.kt`), prefs "fleet" | Ghi bản chụp tối thiểu cho widget F2: mỗi máy (origin, alias) số agent đang chạy / chờ / xong, các refusal key (origin + SHA-256 token, không bao giờ token thô), thời điểm. Định dạng chuỗi thuần tự viết (org.json là stub trong JUnit), không lưu tên agent; `nextAt` không bao giờ lưu. Khôi phục: chạy qua `next(Store.load())` để bỏ máy đã gỡ | test round-trip chuỗi, refusal sống qua restart, máy đã gỡ bị bỏ | logic mới / nghiêm trọng (trạng thái suy từ token trên đĩa) | opus high | opus high + advisor |

P1.T1 trước; P1.T2 và P1.T3 cùng sửa `Watcher.kt` nên chạy tuần tự sau T1.

Trạng thái P1 (2026-11-19): T1, T2, T3 xong, mỗi task qua review opus/high (T1, T3 thêm advisor);
`./gradlew testDebugUnitTest assembleDebug` xanh (WatcherTest 21, SeenTest 7, FleetSnapshotTest 15).
Thử tay CHƯA CHẠY (không có điện thoại trên adb): hai máy / một máy tắt; màn hình tắt không có request;
thông báo agent bị chặn ghi tên máy khi có nhiều máy.

Ghi chú cho F2 (widget): lọc bản chụp "fleet" theo `Store.load()` (file giữ máy đã gỡ tới lần lưu kế);
máy bị từ chối giữ số đếm cũ, widget cần trạng thái "ghép đôi lại".

Quyết định cho P1.T2 (advisor 2026-11-19):
- Chấm của bubble vẫn theo `Store.last()`; thông báo (alert) phủ mọi máy.
- `blockedSeen` / `waitingSeen` tách theo máy (key `Server.key()`), để máy B không bắn lại hay xoá alert của máy A.
- Poll các máy đến hạn song song, mỗi request có timeout; một coroutine duy nhất sở hữu `next()` và luôn truyền đủ `Store.load()`.
- Ngủ tới `nextDue()` (đồng hồ `SystemClock.elapsedRealtime()`); thức khi màn hình bật và khi Store đổi (ghép/gỡ/đổi tên).
- Cổng giữ nguyên (màn hình bật và app không ở trước). Hệ quả ghi nhận: khi app đang mở ở máy A, máy B/C không được theo dõi.
- Receiver `SCREEN_OFF`/`SCREEN_ON` đăng ký trong vòng đời service, không exported.
- Không đổi khi nào `BubbleService` chạy: tắt bubble thì không có watcher.
- Cache `Api` theo `Server.key()`, tỉa theo fleet mỗi vòng.

### P2 — F1 Thông báo có nút (+ F12 bản đầu)

| Task | File | Việc | Xong khi | Độ khó / nghiêm trọng | Làm | Review |
|---|---|---|---|---|---|---|
| P2.T1 (Base: 06ebf104) | `A/Alerts.kt` (mới, tách khỏi `BubbleService.alert`), test | Logic thuần: từ `Fleet` cũ/mới ra danh sách thông báo: proposal mới → `Approve/Reject` (chỉ khi `approve` bật), agent blocked → `Reply/Open` (Reply chỉ khi máy không đòi terminal secret); id ổn định; ẩn mọi nút khi khoá app bật trên Android < 12 | test xanh cho từng nhánh | logic mới / nghiêm trọng (duyệt từ xa) | opus high | opus high + advisor |
| P2.T2 | `A/NotificationActions.kt` (mới, receiver không exported), `AndroidManifest.xml` | `decide(id, approve)`; Reply: gọi lại `/api/agents`, chỉ gõ nếu pane vẫn là agent đó và đang blocked, lọc ký tự điều khiển, chia ≤ 256 ký tự; cập nhật thông báo "Đã duyệt"/lỗi; `setAuthenticationRequired(true)` (Android 12+) khi khoá app bật; `WearableExtender` cho F12 | build xanh; test cho kiểm tra pane trước khi gõ và lọc text | logic mới / nghiêm trọng | opus high | opus high + advisor |
| P2.T3 | `A/BubbleService.kt`, strings (en, vi) | Nối Alerts + NotificationActions vào vòng Watcher; `setGroup` theo máy; `VISIBILITY_PRIVATE` như 90ae9108 | thử tay trên máy thật: duyệt proposal, trả lời agent, khoá app bật | pattern / thường | sonnet medium | opus medium |

P2.T1 và P2.T2 khác file, chạy song song được; P2.T3 sau cùng.

Trạng thái P2 (2026-11-20): T1, T2, T3 xong và commit `4322934b`; mỗi task qua review opus/high, phase
qua advisor. Gradle xanh (Alerts 23, AlertsRefresh 3, NotificationActions 15, NoticeSchedule 3, Watcher
21, FleetSnapshot 15); `just ci` xanh (server thêm `state_seq` vào `/api/agents`). Quyết định của user:
mọi nút đều cần điện thoại mở khoá (`setAuthenticationRequired` trên 31+, receiver từ chối khi máy
khoá trên mọi phiên bản). Thử tay CHƯA CHẠY: duyệt/từ chối, trả lời, khoá app, Wear.
Chưa kiểm chứng: Herdr có tăng `state_change_seq` giữa hai câu hỏi liên tiếp mà không qua "working"
hay không; nếu không, chặn trả-lời-nhầm-câu chỉ là một phần (cần quan sát `herdr agent list` qua một
chu kỳ chặn → trả lời → chặn). Giới hạn đã biết: khởi động lại service báo lại tối đa 8 thông báo; bấm nút thất bại để lại thông báo
không còn nút; agent bị chặn lại giữa hai lần poll thì trả lời nhận "moved on".

Gate mỗi phase: `cd android && ./gradlew testDebugUnitTest assembleDebug`; phase có đổi Rust thì thêm `just ci`.
QA tay bắt buộc trên điện thoại thật (adb hiện không có máy kết nối): thông báo, nút, màn hình khoá, Wear (nếu có).
