# Điều khiển từ xa bằng điện thoại

OFA tự phục vụ một web app (PWA) nhỏ. Mở nó trên điện thoại để xem OFA đang làm
gì, từ chối hoặc (nếu bạn cho phép) duyệt các đề xuất của autopilot, và dừng khẩn
cấp. Không có máy chủ trung gian, không có tài khoản, không có app store.

## Bật

Remote control **tắt mặc định**. Mọi thứ cần để kết nối nằm trong cửa sổ **Điều khiển
từ xa** (`ofa remote open`, hoặc **Cài đặt → Kết nối → Điều khiển từ xa → Mở cửa sổ ghép
đôi**): công tắc bật/tắt, chọn mạng (**Mạng nội bộ**, **Tailscale**, **Máy này**, kèm
địa chỉ máy có trên mỗi mạng), liên kết để sao chép, mã QR, các bước ghép đôi, quyền
(**Cho phép duyệt**, **Terminal trên điện thoại**), mục khắc phục sự cố và danh sách
điện thoại đã ghép. Mọi thay đổi áp dụng ngay, không cần khởi động lại: tắt điều khiển
từ xa hoặc đổi quyền thì luồng trực tiếp đang mở dừng ngay và kết nối đang mở không trả
lời thêm yêu cầu nào (kết nối rảnh tự đóng sau tối đa 10 giây); điện thoại kết nối lại
theo thiết lập mới.

Dưới phần chọn mạng là một dòng về Tailscale cài trên máy này, đọc từ
`tailscale status --json` khi mở cửa sổ và khi bấm **Làm mới**: chưa cài (nút mở trang tải
Tailscale), dịch vụ chưa chạy, đang tắt, chưa đăng nhập (nút mở trang đăng nhập khi daemon đưa
ra một trang `https://login.tailscale.com/`), đang chờ admin duyệt máy (nút mở trang quản trị),
đang kết nối, đang bật, đang bật nhưng máy không có card mạng Tailscale (điện thoại không tới được
qua nó), hoặc không đọc được trạng thái. Trên Linux dòng này hiện lệnh để sao chép (`sudo systemctl enable
--now tailscaled`, `sudo tailscale up`); trên macOS nó chỉ tới app Tailscale. OFA
không tự chạy lệnh nào, không tự đổi `bind` và không nhúng Tailscale riêng. Khi máy đã có địa
chỉ Tailscale trên card mạng mà không hỏi được CLI (không tìm thấy ở đường dẫn snap/nix, quá giờ),
dòng này ghi "Tailscale đang bật" thay vì báo chưa cài; trạng thái rõ ràng như đang tắt hay chưa
đăng nhập thì vẫn hiện. Trên Windows OFA không hỏi CLI (chưa kiểm chứng), nên khi không có địa chỉ
Tailscale dòng này ghi không đọc được trạng thái.

Trang Cài đặt chỉ còn nút mở cửa sổ và hai ô **Nâng cao**: **Địa chỉ** (cho địa chỉ mà
phần chọn mạng không có) và **Cổng**; hai ô này cũng áp dụng ngay. Địa chỉ công khai bị
từ chối ngay khi nhập.

Cửa sổ và trang Cài đặt ghi các khóa `enabled`, `bind`, `port`, `allow_approve`, `allow_terminal` vào tệp
`ofa-remote.toml` đặt cạnh `config-gpui.toml` (thường là
`~/.config/herdr/ofa-remote.toml`) và giữ nguyên phần còn lại (`allowed_hosts`, chú
thích). `allowed_hosts` chỉ sửa trong tệp. Tệp lỗi cú pháp thì trang hiện lỗi và khóa
các ô cho tới khi bạn sửa tệp. Viết tay tệp cũng được, rồi khởi động lại OFA:

```toml
enabled = true
bind = "100.101.102.103"   # địa chỉ Tailscale hoặc IP mạng nội bộ của máy này
port = 7878                # mặc định 7878
allow_approve = false      # true: điện thoại được phép duyệt (xem "Quyền")
allow_merge = false        # true: điện thoại được merge pull request đang focus (chỉ sửa trong tệp)
allow_cleanup_request = false   # true: điện thoại được yêu cầu mở drawer Dọn rác trên máy tính
phone_cleanup = "off"           # "ask" (như allow_cleanup_request = true) hoặc "confirm_on_phone": điện thoại chọn và xác nhận xoá
allowed_hosts = ["mac.tail1234.ts.net"]   # tên máy thêm vào, vd MagicDNS
```

`bind` chỉ được là máy này (`127.0.0.1`, `::1`), mạng riêng (`10/8`, `172.16/12`,
`192.168/16`, `169.254/16`, `fc00::/7`, `fe80::/10`) hoặc Tailscale (`100.64/10`).
Địa chỉ công khai và `0.0.0.0`/`::` bị từ chối khi nạp tệp, nên OFA không tự mở ra
Internet. Mặc định `127.0.0.1` chỉ truy cập được từ chính máy tính.

Tệp không chấp nhận khoá lạ, nên bản OFA cũ hơn (chưa biết `allow_merge`) từ chối
cả tệp có dòng `allow_merge` và điều khiển từ xa không chạy cho tới khi xoá dòng đó.
Chỉ thêm `allow_merge` khi mọi máy dùng chung tệp này đã chạy bản OFA có nó.

`ofa remote` cho biết trạng thái; `ofa remote open` mở cửa sổ **Điều khiển từ xa**.

## Ghép đôi

1. Chạy `ofa remote open` (hoặc mở cửa sổ từ app), bật điều khiển từ xa và chọn mạng.
2. Trong app OFA Remote, chạm **Quét mã QR** và đưa camera vào mã trong cửa sổ (cùng
   mạng hoặc cùng tailnet); hoặc quét bằng camera điện thoại để mở trang web. Trang
   mở ra và tự ghép đôi. Hoặc mở `http://<bind>:<port>` rồi nhập tay mã sáu số.
3. Mã hết hạn thì bấm **Tạo mã ghép đôi mới**.

Mã QR chứa đường dẫn `http://<bind>:<port>/#code=<sáu số>`. Mã nằm sau dấu `#`, trình
duyệt không gửi phần đó lên máy chủ, và trang xóa nó khỏi thanh địa chỉ ngay khi ghép,
nên một dấu trang hay đường dẫn chia sẻ sau đó không còn chứa mã.

Mã chỉ hiện trong cửa sổ OFA, không bao giờ in ra dòng lệnh để agent không đọc
được; có hiệu lực hai phút và năm lần thử. Điện thoại nhận một token ngẫu nhiên
(lưu trong `localStorage` của trình duyệt); OFA chỉ giữ **SHA-256** của nó trong
`remote-devices.json` (thư mục trạng thái), tối đa 8 điện thoại. Gỡ từng điện thoại
hoặc tất cả trong cửa sổ, hoặc bấm **Quên điện thoại này** trên điện thoại.

Có thể "Thêm vào màn hình chính" để dùng như app.

Khi ghép đôi, câu trả lời có thêm `device.wake` `{mac, broadcast}` nếu máy tính bind vào địa chỉ mạng
nội bộ (IPv4 riêng): địa chỉ phần cứng của card mạng đó và địa chỉ broadcast của mạng, để app Android
gửi gói Wake-on-LAN khi máy tắt. Địa chỉ này định danh thiết bị nên chỉ đi tới điện thoại đã ghép
(trong câu trả lời ghép đôi và `GET /api/wake-info`), không bao giờ nằm trong overview hay luồng.
Máy bind Tailscale hoặc loopback không có `wake`, vì gói broadcast không đi qua Tailscale. Đọc card
mạng chỉ làm trên Linux và macOS (`getifaddrs`); trên Windows không có, nên không có `wake`.
Phần macOS chưa được biên dịch hay chạy thử ở đây.

## Dấu trang và kết nối đã lưu (trên điện thoại)

Sau khi ghép đôi, địa chỉ trang sạch (không mã, không token), nên đánh dấu trang trong
trình duyệt hay thêm vào màn hình chính đều mở lại đúng kết nối: token nằm trong
`localStorage` của địa chỉ đó. Tab **Kết nối** còn lưu danh sách các địa chỉ OFA
(tên và đường dẫn) để mở lại từ nơi khác, ví dụ máy ở nhà và máy ở cơ quan. Mỗi địa
chỉ là một origin riêng với token riêng; danh sách chỉ giữ tên và đường dẫn, không
giữ token.

## Danh sách điện thoại trên máy tính

Cửa sổ **Điều khiển từ xa** liệt kê mọi điện thoại đã ghép: tên, ngày ghép, và
**Đang kết nối** (có yêu cầu trong 15 giây gần đây, kèm địa chỉ nguồn), hoặc "Thấy
lần cuối ... trước", hoặc "Chưa kết nối từ khi OFA khởi động". Bấm **Thu hồi** để gỡ
một điện thoại, hoặc **Thu hồi mọi điện thoại**: token mất hiệu lực ngay, luồng trực tiếp
đang mở của điện thoại đó kết thúc ở nhịp kế tiếp, lần yêu cầu kế tiếp bị từ chối và nó
trở về màn hình ghép đôi. Trạng thái "đã
thấy" chỉ nằm trong bộ nhớ, không lưu xuống đĩa. `ofa remote status` liệt kê tên các
điện thoại (không có token); thu hồi chỉ làm trong cửa sổ.

## Điện thoại làm được gì

| Việc | Điều kiện |
| --- | --- |
| Xem công ty, chế độ autopilot, số đề xuất đang chờ, kế hoạch gần nhất | đã ghép |
| Xem hàng chờ duyệt và trạng thái các workspace/agent | đã ghép |
| Từ chối đề xuất | đã ghép |
| Dừng khẩn cấp (tắt mọi autopilot, xóa hàng chờ) | đã ghép |
| **Duyệt** đề xuất | `allow_approve = true` |
| Mở màn **Điều phối** (công ty, ngân sách, tóm tắt, bảng issue/PR đồng bộ, lịch chạy, lượt chạy/cổng chất lượng/dòng thời gian/đánh giá, sơ đồ tổ chức/vai trò mẫu, chạy song song, tin nhắn agent) | đã ghép (lệnh mở dialog, chạy agent hoặc gửi tin qua cổng terminal và `/api/control`) |
| **Dọn rác…**: yêu cầu máy tính mở drawer Dọn rác | `phone_cleanup = "ask"` (hoặc `allow_cleanup_request = true`): chỉ mở drawer, người ngồi ở máy tính phải xem và xác nhận. `"confirm_on_phone"`: điện thoại chọn mục cấp người dùng và xác nhận, drawer đếm ngược 10 giây rồi xoá; nhóm root, volume và container Docker vẫn phải xác nhận ở máy tính |
| Xem terminal đang focus, gõ chữ và phím đặc biệt vào đó | `allow_terminal = true`; địa chỉ loopback/Tailscale, hoặc mạng nội bộ kèm `terminal_secret` |
| Gõ một lệnh claude-swap (`/profile`), `/mods` hay `/tutien` vào agent Claude đang chọn, trên máy này hay máy SSH | như terminal; lệnh thay đổi hay xoá thứ gì thì xác nhận trên điện thoại, hộp ghi máy, tab và đúng chữ sẽ gõ; lệnh mang bí mật không bao giờ được gõ (xem "Agent, cuộn và profile") |
| Đọc phần cuối log của một check GitHub Actions | đã ghép |
| **Merge** pull request đang focus | `allow_merge = true` (chỉ trong tệp, mặc định tắt); xác nhận trên điện thoại |

Duyệt từ điện thoại đi qua đúng đường duyệt của cửa sổ Autopilot: hành động chạy
với tư cách bạn, qua quyền của công ty (`policy`), nên `deny`, vai trò, ngân sách và
cổng review vẫn áp dụng. Điện thoại **không** mở shell mới ngoài tab Herdr. Mọi thứ
gửi chữ tới agent (gõ vào terminal, trả lời menu agent đang chờ, lệnh claude-swap, /mods,
/tutien, lệnh `ofa` loại terminal qua `/api/control`) chỉ chạy khi `allow_terminal = true`
và có mã bí mật. Terminal trên điện thoại là bản sao của tab đang focus trên máy tính
(xem "Terminal").

## Terminal

Trên điện thoại, tab **Terminal** hiện tab đang focus trên máy tính và cho gõ vào pane
đang focus. Bật bằng nút **Cho phép terminal trên điện thoại** trong cửa sổ Điều khiển
từ xa, hoặc `allow_terminal = true`. Mặc định tắt.

- Chỉ phục vụ trên địa chỉ máy này hoặc Tailscale. Địa chỉ mạng nội bộ (Wi-Fi) bị từ
  chối, vì HTTP thuần để lộ cả lệnh gõ.
- Nút **Phím** mở danh sách phím đặc biệt (Esc, Tab, mũi tên, Ctrl+C...). Nút **Gọn**
  co chữ theo bề rộng màn hình để thấy được nhiều dòng hơn.
- Chữ trong pane được hiển thị dưới dạng văn bản: ký tự điều khiển bị thay bằng khoảng
  trắng, nên không escape nào từ terminal chạy được trên điện thoại.
- Terminal là bản sao tab đang focus, không chọn được agent riêng. Ảnh và đồ họa trong
  terminal không hiện.

## Terminal qua mạng nội bộ (LAN)

Trên địa chỉ LAN, terminal chỉ chạy khi có khóa bí mật trong `ofa-remote.toml`:

```toml
allow_terminal = true
bind = "192.168.1.25"
terminal_secret = "chuoi-ngau-nhien-dai-16-den-128-ky-tu"
```

Khóa gồm 16–128 ký tự ASCII nhìn thấy được, chỉ đặt trong tệp (Cài đặt không ghi nó).
Trang web hỏi khóa ở tab Terminal và chỉ giữ trong tab đó (`sessionStorage`). Khóa sai
bị từ chối và tính vào giới hạn khóa API. Giới hạn này tính theo từng địa chỉ: 10 lần sai
trong một phút chỉ khóa địa chỉ đã gửi chúng trong một phút, điện thoại khác vẫn dùng
bình thường. Nếu đã đặt khóa, nó được yêu cầu ở mọi địa chỉ.
Lưu ý: vẫn là HTTP thuần, khóa chỉ chặn thiết bị khác trên Wi-Fi, không chống được người
nghe lén được lưu lượng mạng. Qua Tailscale thì an toàn hơn.

Không cần khóa chỉ khi `bind` là loopback hoặc đúng dải Tailscale: `fd7a:115c:a1e0::/48`
và `100.64.0.0/10`. Dải IPv4 đó là không gian CGNAT dùng chung nên không phân biệt được
bằng địa chỉ; ở mạng không phải tailnet, hãy đặt `terminal_secret`.

## Bảo mật

- **Không mã hóa trên mạng thường.** Giao thức là HTTP thuần: ai nghe được mạng Wi-Fi
  thấy được token. Qua Tailscale thì lưu lượng đã được WireGuard mã hóa; hãy bind vào
  địa chỉ Tailscale khi có thể.
- Mỗi yêu cầu phải có `Host` hợp lệ (địa chỉ trong dải cho phép, `localhost` hoặc
  `allowed_hosts`, đúng cổng), chặn DNS rebinding từ trang web khác. Riêng địa chỉ IP
  loopback viết dạng số (`127.0.0.1`, `[::1]`) được nhận ở mọi cổng, vì chuyển tiếp SSH
  đi qua cổng cục bộ do máy kia chọn; tên (kể cả `localhost`) vẫn phải đúng cổng. Yêu cầu thay đổi
  trạng thái phải là JSON và có `X-OFA-Remote: 1`, chặn form từ trang khác. Không có
  CORS.
- Mười lần ghép sai hoặc token sai trong một phút khóa mọi yêu cầu API trong một phút.
- Trang web đặt nội dung bằng `textContent`, CSP chặn script/style nội tuyến và mọi
  origin khác.
- Server giới hạn kích thước đầu, thân và thời gian đọc yêu cầu, tối đa 16 kết nối cùng
  lúc và 12 kết nối từ một địa chỉ, để một máy trong LAN không chiếm hết. IPv6 tính
  theo /64, trừ loopback và địa chỉ Tailscale (`fd7a:115c:a1e0::/48`), vốn mỗi địa chỉ
  là một máy. Kết nối thừa nhận 503 rồi bị đóng ngay mà không chờ; điện thoại đã kịp
  gửi yêu cầu có thể thấy kết nối bị reset thay vì 503. Một kết nối giữ mở tối đa 100
  yêu cầu và đóng sau 10 giây rảnh; luồng trực tiếp (bên dưới) tối đa 4 cái cùng lúc.
- Ảnh và tệp gửi lên (thân lớn hơn 8 KiB) được xét trên phần đầu trước khi đọc thân:
  `Host`, content type, `X-OFA-Remote`, token rồi cổng terminal. Thiếu hoặc sai token
  nhận 401 (tính vào lần khóa), terminal tắt hoặc sai khóa nhận 403. Thân không được
  dùng: server gửi lời từ chối, ngừng ghi, rồi đọc bỏ tối đa phần thân đã khai trong 10
  giây trước khi đóng, để điện thoại đang gửi dở vẫn nhận được lời từ chối thay vì bị
  reset. Mỗi lúc chỉ đọc hai thân lớn.
- Agent chạy cùng tài khoản hệ điều hành đọc được `remote-devices.json` nhưng chỉ thấy
  hash. Một agent đã chiếm được token (ví dụ đọc `localStorage` của trình duyệt) sẽ
  hành động như điện thoại: vì vậy `allow_approve` mặc định tắt.

## Máy tính ngang hàng (peer)

OFA trên một máy tính khác có thể ghép đôi với máy này như một điện thoại, qua chuyển
tiếp SSH tới loopback của máy này. Nó có đúng quyền của điện thoại đã ghép đôi, theo
cùng các thiết lập.

- **Bật.** Settings > Remote control > *Let another computer control this one*, rồi
  xác nhận. Khóa `peer_link = true` trong `ofa-remote.toml` một mình không mở gì: lời
  xác nhận được giữ trong `remote-peer.json` ở thư mục trạng thái, và tắt bằng bất cứ
  cách nào cũng xóa nó. Khi bật, OFA mở thêm một listener trên `127.0.0.1:peer_port`
  (mặc định `port + 1`; với `port = 65535` phải đặt `peer_port`), bất kể `bind`.
  Listener điện thoại vẫn như cũ, kể cả khi `bind` là loopback. Nếu cổng peer đã bị chiếm
  (hoặc không mở được), điện thoại vẫn được phục vụ; Settings và `ofa remote status` (khi
  OFA đang chạy) nói rõ listener peer không phục vụ và vì sao. Một tiến trình khác chiếm
  cổng đó có thể giả làm máy này, nên máy điều khiển phải xác thực máy chủ khi kết nối
  (xem P2.T2 trong kế hoạch).
- **Ghép đôi.** Mã trên màn hình, nhập qua listener peer, cho ra một máy peer đã duyệt.
  Không có màn hình thì chạy `ofa remote pair-code` trong shell vào qua SSH (chỉ Linux):
  mã chỉ in ra terminal đó, và máy ghép bằng mã này bắt đầu ở trạng thái **chưa duyệt**
  cho đến khi bạn bấm Approve rồi xác nhận trong Settings trên máy này (H2 sẽ thêm điều
  kiện phải đăng nhập). Ô xác nhận cho biết máy được ghép thế nào, lúc nào, mã được cấp lúc
  nào, và địa chỉ máy khách SSH mà shell đó *báo* (lấy từ `SSH_CONNECTION`, chưa xác minh).
  Mã SSH chỉ dùng được trên listener peer; gửi tới listener điện thoại thì nó là một mã sai
  bình thường và tốn một lượt thử của cả hai mã. Kiểm tra nguồn gốc (tiến trình gọi phải đi
  lên tới `sshd` hoặc `sshd-session` của root, không qua Herdr hay OFA, và phải chính là
  tiến trình đã kết nối: kiểm bằng pidfd trên Linux 6.5+, nếu không thì bằng uid và thời
  điểm khởi động) chỉ là lớp phòng thủ thêm: `ssh localhost ofa remote pair-code` từ một
  pane vẫn qua được, vì thế việc duyệt mới là ranh giới.
- **Token của peer chỉ dùng được trên listener peer.** Mọi yêu cầu ghi của peer cần
  `terminal_secret` đã đặt và gửi đúng, trên mọi địa chỉ bind.
- **Chưa duyệt** thì chỉ dùng được các route mở cho mọi thiết bị (đọc, gõ terminal, gửi
  lệnh, dừng autopilot, bỏ ghép đôi), không có các ngoại lệ của điện thoại.
- Thiết bị chưa duyệt, ghép qua SSH hoặc là peer nằm trong `remote-devices-ext.json`.
  Bản OFA cũ không đọc tệp này, nên hạ cấp sẽ bỏ chúng thay vì coi chúng là điện thoại.
  Giới hạn 8 thiết bị tính chung cả hai tệp. Mỗi lần lưu, cả hai tệp mang cùng một khóa
  `rev`. Bản OFA cũ bỏ khóa này khi lưu `remote-devices.json`, nên sau khi hạ cấp rồi nâng
  cấp lại (hoặc nếu máy tắt giữa hai lần ghi), `rev` lệch nhau và mọi thiết bị trong tệp
  thứ hai trở về **chưa duyệt**, phải duyệt lại: bản cũ không thấy chúng nên không thể đã
  gỡ chúng.
  Vì thế lệnh "quên mọi điện thoại" của bản cũ không quên các máy peer: khi nâng cấp lại, chúng
  vẫn còn ghép đôi nhưng **chưa duyệt**, cho đến khi bạn gỡ chúng trong Settings trên máy này.
- Trên loopback, token sai và mã ghép sai bị khóa riêng: một tiến trình cục bộ đoán token
  không khóa được việc ghép đôi, và việc ghép đôi vẫn giữ mức khóa chặt. Mỗi listener đếm
  kết nối riêng, nhưng một tiến trình cục bộ vẫn có thể chiếm hết 24 chỗ của loopback.
- `ofa remote status` cho biết cổng peer, listener peer có đang phục vụ không (khi OFA
  đang chạy), và từng thiết bị là `phone` hay `computer`, đã duyệt hay chưa.

### Trên máy điều khiển

- Menu chuột phải của một thiết bị SSH đã lưu có mục **Máy tính từ xa…**. Chưa ghép đôi thì
  nhập mã mà máy kia hiện, hoặc bấm **Lấy mã qua SSH** để OFA chạy `ofa remote pair-code`
  trên máy đó. Trước khi gửi mã, OFA đọc `ofa remote status --json` qua SSH để biết cổng
  peer và khóa công khai Ed25519 của máy kia, mở forward SSH tới `127.0.0.1:peer_port` của
  máy đó (không bao giờ tới cổng điện thoại), và bắt đầu bên kia ký một nonce mới bằng khóa
  ấy. Bên kia không ký được thì OFA không gửi gì: không mã, không token, không secret. Mỗi
  yêu cầu sau đó đều kiểm tra lại như vậy.
- Token và khóa đã ghim nằm trong `peers.json` ở thư mục trạng thái (mode 0600, ghi nguyên
  tử, không bao giờ ở tệp cấu hình). Tệp không phải của bạn hoặc có quyền rộng hơn 0600 thì
  bị từ chối chứ không đọc.
- **Kiểm tra** cho biết máy kia đã duyệt máy này chưa. **Quên** xóa việc ghép đôi trên máy
  này; hãy gỡ nó ở máy kia nữa.
- Khi đã ghép đôi, ô nhập nhận secret terminal của máy kia để gõ vào terminal ở đó. Secret
  chỉ nằm trong bộ nhớ, bị xóa khi quên, khi thoát OFA, hoặc sau 3 lần bị từ chối liên tiếp,
  và không bao giờ được ghi xuống đĩa hay in ra.
- `ofa remote peers [--json]` liệt kê các máy đã ghép đôi (tên, thiết bị SSH, ngày ghép),
  không bao giờ in token.
- `ofa remote peer run NAME -- WORDS...` chạy `ofa WORDS` trên máy đã ghép NAME (tên, hoặc
  thiết bị SSH) qua OFA đang chạy trên máy này: OFA mở kết nối như **Kiểm tra**, gửi các từ tới
  `/api/control` của máy kia (xem dưới), kèm secret terminal nếu đã nhập, rồi in output
  `--json` của lệnh. Máy kia quyết định lệnh nào được chạy. Lệnh cần xác nhận trả
  `confirm_on_computer`, trừ khi máy kia bật "Cho thiết bị đã ghép đôi tự xác nhận hành động":
  khi đó cửa sổ OFA trên cùng của máy này mở hộp **Xác nhận trên …?** với tên máy kia và đúng câu
  chữ nó gửi (tối đa 512 ký tự, không ký tự điều khiển), lệnh in ra rằng đang chờ xác nhận ở
  cửa sổ, và chỉ bấm **Có** (không phải Enter) mới gửi lại ticket. Kết quả hiện thành thông báo
  trên cửa sổ. Không cờ `ofa` nào xác nhận thay. Cờ đặt sau `--` thuộc về lệnh
  chạy bên kia. Lệnh chuyển tiếp từ một thiết bị đã ghép không đi tiếp tới máy thứ ba.

Tab Tổng quan còn hiện dòng **Tóm tắt** khi một routine `action = "digest"` vừa chạy
(xem `docs/multi-agent.md`); nó chỉ là bản mới nhất, trong bộ nhớ của app.

## Chạy lệnh `ofa` từ xa (`/api/control`)

`POST /api/control` với `{"args": ["status"]}` (tối đa 64 từ, 4 KiB) chạy một lệnh `ofa` trong
app trên máy này rồi trả output `--json` của lệnh (tối đa 256 KiB). Từng lệnh được phân loại:
lệnh chỉ đọc và thao tác nhỏ chạy ngay; lệnh gõ vào terminal hay chạy agent (`routine run`,
`gate run`, `task start`, `message send`...) phải qua cổng terminal (`allow_terminal` và mã bí mật);
lệnh phá hủy hoặc ra ngoài (`app quit`, `window detach`, `pr merge`, `ports forward`...) trả
`403 confirm_on_computer`; lệnh đã có route riêng kèm xác nhận (`tab close`, `task cancel`) trả
`use_typed_route`; còn lại (cả nhóm `remote`, `config set`, lệnh ghi file, lệnh theo dõi sự kiện,
lệnh dựa vào pane của người gọi) trả `403` với mã lý do. Lệnh không dùng pane, workspace hay thư
mục làm việc của app; lệnh làm việc trong checkout phải có `--repo` chỉ đúng thư mục gốc Git
(top-level) của một thư mục đang mở trong một pane của máy này, không phải một repo cha chứa nó và
không bao giờ là thư mục home (hay cha của nó), nếu không trả `not_open_checkout`. `code read` và
`git commit` (chạy hook và `git add -A`) phải qua cổng terminal. `code read` và `docs` từ chối
(`secret_path`) đường dẫn vào `.git/`, `.ssh/`, `.gnupg/`, `.aws/` và tên hay chứa bí mật (`.env*`,
`*.pem`, `*.key`, `*.p12`, `*.pfx`, `id_rsa*`, `id_ed25519*`, `id_ecdsa*`, `id_dsa*`,
`credentials*`, `.netrc`, `.git-credentials`, `.npmrc`, `.pypirc`). Trước khi đăng nhập, nó chỉ
trả lời khi công tắc "Cho phép điều khiển từ xa trước khi đăng nhập" bật.

### Tự xác nhận trên thiết bị (ticket)

Mặc định, lệnh phá hủy hoặc ra ngoài trả `confirm_on_computer`. Settings > Remote có công tắc
**Cho thiết bị đã ghép đôi tự xác nhận hành động** (`allow_remote_confirm`); nó chỉ bật được qua
hộp thoại ở đó và chỉ khi đã đặt `terminal_secret`. Lời xác nhận nằm trong `remote-confirm.json` ở
thư mục trạng thái; sửa tệp cấu hình một mình không bật được, và tắt bằng bất cứ cách nào (hay bỏ
`terminal_secret`) đều xóa nó. Hiện tự xác nhận được: `app quit` (dưới service thì về headless) và
`window detach` (host đang chọn của cửa sổ trên cùng), `window close [ID]`, `workspace close ID`,
`worktree remove ID` (chỉ worktree trên Herdr của chính máy này; kiểm tra sạch & `HEAD`), `task tidy ID` (kiểm tra lại các cặp `(task, HEAD)`
khi đổi phiếu), `checkpoint restore ID` (kiểm tra lại
checkout, nhánh và `HEAD` dưới khoá riêng, lưu checkpoint hiện tại trước khi khôi phục),
`processes kill PID --pane ID` (kiểm tra lại PID + thời điểm khởi chạy và cây con của pane dưới khoá
riêng trước khi gửi `SIGTERM`), `git push`, `pr create`, `pr comment`, `pr review`, `pr queue`
(ràng buộc theo đúng commit SHA hoặc `head` của PR; lời xác nhận nêu tên repo `owner/repo` hay tên
checkout, và nội dung bình luận/review rút gọn kết thúc bằng `…` khi bị cắt; `pr create` từ chối
khi nhánh là nhánh mặc định trước khi push), `k8s scale`/`restart` (kiểm tra lại
`metadata.generation` dưới khoá riêng) và `argocd sync`/`rollback` (lời xác nhận nêu server và
context của argocd; ghim `status.sync.revision` và id lịch sử triển khai mới nhất; `rollback` không
kèm `--revision` được chốt thành id lịch sử trước đó ngay khi cấp ticket và chạy đúng id đó; ứng dụng
không tồn tại thì không cấp ticket). `ports forward` và `teleport` xác nhận trên máy tính. Dọn dẹp thiết bị SSH từ điện thoại vẫn
để lại trên máy tính (chưa mở rộng ngoại lệ 2026-11-29 theo Q11b).

Với cấu hình (`config set`/`unset`), relay chỉ cho phép danh sách khoá giao diện an toàn (màu tuỳ
chỉnh `colors.*`, `theme`, `font`, bố cục, thanh trạng thái, âm thanh, thông báo); mọi khoá bí mật,
`remote.*`, `updates.*`, `features.*`, `cleanup.*` và khoá lạ đều bị từ chối với lỗi `credentials`.
`config get` cũng chặn các nhóm bí mật (`remote`, `linear`, `discord`, `grafana`, `github`,
`databases`). `integrations install-skill` luôn xác nhận trên máy tính.

Với P4.K, `update install` luôn xác nhận trên máy tính (chờ đăng nhập trước login); `logs` yêu cầu
cổng terminal + secret, tự động ẩn bí mật và giới hạn 200 dòng / 64 KiB khi đi qua relay;
`logs --path` bị từ chối (`credentials`) và `diagnostics bundle` bị từ chối (`writes_path`).

1. Thiết bị gửi lệnh như thường, kèm `X-OFA-Terminal-Secret`. Máy tính kiểm tra thiết bị đã duyệt,
   đã có người đăng nhập, đúng mã bí mật, rồi trả `428 {"error": "confirm_required", "ticket",
   "text", "host", "expires_in": 60}`. `text` nêu tên máy này và đúng hành động (tối đa 512 ký tự,
   kết thúc bằng `…` khi bị cắt; ký tự điều khiển và ký tự định dạng vô hình như zero-width hay
   bidi bị thay bằng dấu cách). `workspace close` nêu cả host của workspace.
2. Thiết bị hiện `text` trong hộp xác nhận của nó. Bấm xác nhận thì gửi lại đúng các từ đó kèm
   `"ticket"` và mã bí mật. Mọi cổng được kiểm lại; ticket bị tiêu ngay, dù sau đó có chạy hay
   không.
3. Trên UI thread, máy tính nhìn lại mục tiêu (cửa sổ, host, kết nối). Không đổi thì chạy và trả
   `202 {"started", "ran": true}`; đổi rồi thì `409 {"error": "target_changed", "ran": false}`.
   `worktree remove` chỉ được giao cho Herdr, chưa có trả lời: `202 {"started", "ran": false,
   "queued": true}`. Chạy mà hỏng (mạng, GitHub, argocd...) thì `502 {"error": "run_failed",
   "ran": ...}`: `ran: false` khi chưa có gì xảy ra, `ran: true` khi một phần đã xảy ra (ví dụ nhánh
   đã push nhưng tạo PR hỏng; argocd hỏng giữa chừng).

Ticket chỉ dùng một lần, cho đúng thiết bị và đúng lệnh (lệnh khác: `ticket_mismatch`), sống 60 giây
theo cả đồng hồ đơn điệu lẫn đồng hồ tường (máy ngủ không kéo dài nó), mỗi thiết bị giữ tối đa 4
ticket, và mất khi thiết bị bỏ ghép hoặc khi cài đặt điều khiển từ xa đổi. Ticket hết hạn hoặc đã
dùng trả `409 ticket_expired`. Socket điều khiển cục bộ không có trường nào mang ticket.

## Cảnh báo

Trong Cài đặt của trang điện thoại, **Bật cảnh báo** làm trang báo khi có đề xuất
mới trong hàng chờ hoặc một agent vừa ngừng làm việc: một dòng thông báo trong
trang, số đếm trên tiêu đề tab và rung máy khi trang bị ẩn; nếu địa chỉ là https và
bạn cho phép thì thêm thông báo hệ thống. Trang vẫn phải đang mở (trình duyệt di
động có thể làm chậm hoặc tạm dừng trang nền): **không có thông báo đẩy** khi đã
đóng trang, vì OFA không có máy chủ đẩy. Lựa chọn nằm trong `localStorage` của
điện thoại.

## Luồng trực tiếp

`GET /api/stream` là luồng sự kiện (server-sent events) để điện thoại thấy thay đổi
ngay khi xảy ra, không phải hỏi lại mỗi vài giây. Gửi kèm `Authorization` như mọi
lệnh gọi khác; thêm `X-OFA-Terminal: 1` để nhận cả terminal (và `X-OFA-Terminal-Secret`
khi cần khóa). Các sự kiện:

| Sự kiện | Nội dung |
| --- | --- |
| `overview`, `queue`, `agents` | JSON như `/api/overview`, `/api/queue`, `/api/agents`; chỉ gửi khi có thay đổi (kiểm tra mỗi giây) |
| `screen` | như `/api/terminal`; kiểm tra mỗi 200 ms, chỉ gửi khi màn hình đổi |
| `terminal-error` | một lần, khi terminal tắt hoặc sai khóa; `{error, message}` |
| `unavailable` | một lần khi OFA không trả lời được phần đó, và gửi lại khi hồi phục |

Luồng gửi dòng `: ping` mỗi 10 giây và tự kết thúc sau 10 phút; điện thoại kết nối
lại ngay. `/api/overview`, `/api/queue`, `/api/terminal` vẫn hoạt động cho trình duyệt.

## Agent, cuộn và profile

| Lệnh gọi | Việc | Điều kiện |
| --- | --- | --- |
| `GET /api/agents` | thêm mảng `agents` (pane, workspace, tên, trạng thái, `state_seq` tăng mỗi lần trạng thái đổi, để điện thoại phân biệt câu hỏi nó trả lời với câu hỏi sau, `favorite` true khi agent được gắn sao) và `tabs` bên cạnh `workspaces` | đã ghép |
| `POST /api/agents/favorite` `{pane_id, favorite}` | gắn sao (`favorite: true`) hoặc bỏ sao một agent trên máy này; agent có sao được liệt kê đầu tiên trong sidebar máy tính và trên điện thoại. Trả `{}`; 404 với `error: "no_agent"` khi không có agent nào chạy trong pane đó (bỏ sao vẫn được khi pane đang có sao); 400 khi `pane_id` thiếu hoặc quá dài, hay `favorite` không phải boolean. Sao được lưu trên máy tính (`agent-favorites.json`) và bị bỏ khi Herdr khởi động lại, vì id pane bắt đầu lại | đã ghép |
| `POST /api/terminal/focus` `{pane_id}`, `{tab_id}` hoặc `{workspace_id}` | chuyển máy tính sang agent, tab hoặc workspace đó, như bấm ở sidebar | như terminal |
| `POST /api/tabs/rename` `{tab_id, name}` | đổi tên một tab của phiên trên chính máy này bằng lệnh `tab.rename` của daemon, như mục Rename trong menu tab. `name` được cắt khoảng trắng hai đầu, không rỗng, tối đa 64 ký tự, không có ký tự điều khiển (máy tính không đặt giới hạn độ dài, giới hạn này của điện thoại). Trả `{queued: true}` khi đã xếp hàng, chưa phải daemon đã xác nhận. Tab không có trong kết nối của cửa sổ, hoặc cửa sổ đang ở phiên SSH/WSL, trả 409 (không phải 404, vì 404 nghĩa là OFA cũ chưa có route này); tên sai trả 400. Các kiểm tra theo kết nối của cửa sổ (tab thuộc phiên, phiên SSH/WSL) cần cửa sổ GPUI nên chưa có test tự động; test route chỉ dùng backend giả | như terminal |
| `POST /api/panes/rename` `{pane_id, name, host_id?}`, `POST /api/workspaces/rename` `{workspace_id, name, host_id?}` | đổi tên một pane hoặc workspace bằng `pane.rename` / `workspace.rename` của daemon, như mục Rename trong menu pane và menu workspace; `name` được kiểm tra giống `/api/tabs/rename`, `host_id` chọn máy SSH như ở các route khác; id không có trong phiên thì trả 409 | như terminal |
| `POST /api/worktrees/new` `{workspace_id, branch?}` | tạo worktree mới từ repository của workspace đó trên máy đang chọn, như hộp New worktree: `branch` là tên nhánh Git hợp lệ (tối đa 200 byte), bỏ trống thì Herdr tự đặt; trả 202 `{started}` ngay, còn sidebar trên máy tính theo dõi tới khi Herdr làm xong. Đang có một worktree đang tạo thì trả 503; xoá worktree vẫn xác nhận trên máy tính | như terminal |
| `POST /api/command` `{command, name?}` | mở workspace, tab (kèm `name` tùy chọn để đặt tên ngay khi tạo, kiểm tra giống `/api/tabs/rename`), chia pane (`workspace`, `tab`, `split_right`, `split_down`) hoặc đổi tab (`next_tab`, `previous_tab`); không có lệnh đóng | như terminal |
| `POST /api/terminal/input` `{..., pane_id}` | gõ vào pane của một agent mà không đổi focus | như terminal |
| `POST /api/terminal/input` `{inputs: [...], pane_id?, host_id?}` | gõ cả một dòng trong một request: `inputs` là 1 đến 64 input dạng `{text}`, `{key}` hoặc `{key: "char", char, ctrl: true}`, tổng chữ tối đa 2048 ký tự, gõ theo thứ tự; mỗi Enter đi trong một message riêng tới pane để chữ trước nó không bị đọc thành một lần dán, và sau chữ thì chờ 150 ms (như Enter của ghi chú trình duyệt) để agent nhận xong chữ rồi mới gửi. Mọi input được kiểm tra trước khi gõ: một input sai thì không gõ gì và trả 400 `bad_inputs` (không lẫn `text`/`key` ở ngoài `inputs`). Hỏng sau khi một phần đã vào pane thì trả 500 `partly_typed`, không bao giờ 4xx, để điện thoại không gõ lại. OFA cũ đọc batch như một phím không tên và trả 400 `bad_request`; điện thoại khi đó gửi từng input một và nhớ điều đó cho máy này. Gõ, bấm hay cuộn đều làm luồng terminal lấy mẫu mỗi 16 ms trong 2 giây | như terminal |
| `POST /api/terminal/scroll` `{lines}` | cuộn pane đang focus (dương là lên, tối đa 5000) | như terminal |
| `POST /api/terminal/click` `{row, offset, text, revision}` | bấm chuột trái vào ô điện thoại chạm: `row` là dòng của màn hình đã nhận (dưới 500), `offset` là vị trí UTF-16 trong chữ của dòng (tối đa 4096), `text` là dòng đó như điện thoại hiển thị (tối đa 4 KiB), `revision` là `revision` của màn hình đó (tối đa 256 byte); `X-OFA-Pane: focused` khi điện thoại chỉ xem pane đang focus. Trả `{queued: true}`, hoặc `{queued: false, reason}` với `changed` (dòng đã đổi, focus đã sang pane khác, hoặc màn hình đang dựng lại), `no_mouse` (chương trình không đọc chuột), `outside` (ngoài chữ hoặc ngoài pane), `popup` (popup đang mở trên máy tính) | như terminal |
| `X-OFA-Pane: focused` | trên `/api/terminal` và luồng: chỉ gửi pane đang focus, không cả tab | như terminal |
| `POST /api/terminal/image` | dán ảnh (PNG, JPEG, WebP, tối đa 8 MiB; `X-OFA-Pane-Id` tuỳ chọn) vào pane như dán ảnh trên máy tính | như terminal |
| `POST /api/terminal/file` | lưu tệp (tối đa 8 MiB, tên gửi trong `X-OFA-File-Name`) vào `phone-files/` của thư mục trạng thái, chỉ chủ máy đọc được, giữ 50 tệp mới nhất, rồi dán đường dẫn vào pane như kéo thả tệp | như terminal |
| `GET /api/ports` | các cổng đang lắng nghe trên máy này và cổng nào đang mở cho chính điện thoại đang hỏi (`shared` không liệt kê trang của điện thoại khác) | như terminal |
| `POST /api/cleanup/ask` | yêu cầu máy tính mở drawer Dọn rác (như `ofa cleanup open`) để người ở máy xác nhận; không xoá gì, drawer đang mở thì để nguyên, trả `{"asked": true}`. Cờ tắt: 403 `cleanup_disabled`; cửa sổ không hiện phiên của chính máy này: 409 `refused`. `overview` có `cleanup_request` cho biết cờ | `phone_cleanup` khác `off` |
| `POST /api/cleanup/open` | tên mới của `/api/cleanup/ask`, cùng hành vi; cả hai có cooldown 30 giây (429 `too_soon`) | `phone_cleanup` khác `off` |
| `GET /api/cleanup` | không mở hay quét gì: `setting`, và `auto` `{after_scan, every_hours, ssh}` (cờ tự dọn rác trong config; bỏ trống khi không đọc được config); với `confirm_on_phone` còn có các dòng được chọn (`id`, `phone`), `scan`, trạng thái và báo cáo (`report.unconfirmed`/`more_unconfirmed`: mục máy SSH có thể đã xoá, không xác nhận được), `host` (đích SSH của máy đã quét, không có khi quét chính máy này; có `host` thì điện thoại chỉ xem, không dòng nào `phone: true`), và `auto` có thêm `consent` (`on`/`not_confirmed`/`off` cho từng phạm vi), `next_due`, `last_skip`, `delay_secs`, `max_gib`, `state_file`, `running` `{run, phase, host, trigger, countdown_left}` và 5 bản ghi mới nhất trong `history`. `junk` `{every_minutes, docker}` (cờ dọn tiến trình rác) cho mọi điện thoại đã ghép, và với `confirm_on_phone` thêm `consent` (`schedule`, `docker`), `next_due`, `last_skip`, `last_finished`, `term_secs`, `platform`, `state_file`, `running` `{run, phase, trigger}` và 5 bản ghi dọn tiến trình rác mới nhất trong `history`. Config và tệp trạng thái được đọc lại tối đa mỗi 3 giây (lần thay đổi qua `POST /api/cleanup/auto` thấy ngay); `running` luôn là hiện tại | `setting` và cờ `auto`: đã ghép; phần còn lại: `confirm_on_phone`, cộng `terminal_secret` ngoài Tailscale/loopback |
| `POST /api/cleanup/remove` `{scan, window, ids}` | tối đa 300 `ids`; trả 202 `{started, starts_in}`, rồi máy tính đếm ngược 10 giây và kiểm lại từng mục. Từ chối: 400 `bad_request`, 403 `not_allowed`, 403 `ssh_device` (lần quét là của máy SSH: "Confirm a clean up on an SSH device at the computer", chỉ người ở máy tính xác nhận), 409 `changed`/`busy`/`not_local`, 429 `too_soon` (30 giây) | `confirm_on_phone`, như `GET` |
| `POST /api/cleanup/cancel` `{scan, window}` | dừng đếm ngược, trả `{cancelled: true}`; 409 `nothing_pending` | `confirm_on_phone`, như `GET` |
| `POST /api/cleanup/auto` `{after_scan?, every_hours?, ssh?: false, confirm?}` | đổi tự dọn rác. Tắt (kể cả `ssh: false`) và đổi `every_hours` (0 là tắt, hoặc 6 đến 2160) có hiệu lực ngay, trả 200 `{auto}`. `ssh: true`: 403 `ssh_at_computer`, máy SSH chỉ bật được trong Cài đặt > Dọn rác trên máy tính. Bật một phạm vi mà điện thoại này (theo `Device.id` khi ghép, không theo tên nó gửi) chưa từng xác nhận: 409 `{confirm_needed: true, nonce, scopes, text: {title, deletes, never}, expires_in: 120}`, không ghi gì; điện thoại hiện `text` rồi gửi lại cùng body với `confirm: nonce`, máy tính ghi dấu xác nhận của thiết bị đó, bật phạm vi và ghi config. Nonce dùng một lần, gắn với id thiết bị và đúng các phạm vi đó, hết hạn sau 2 phút; nonce sai, đã dùng, hết hạn, của thiết bị khác hay phạm vi khác: 409 `confirm_needed` mới. Dấu xác nhận của Cài đặt hay của điện thoại khác không thay được. Tệp trạng thái của bản OFA khác: 409 `other_version` khi bật. Body sai hay có trường lạ: 400 `bad_request`; 429 `too_soon` (30 giây, chỉ tính lần đã thật sự đổi gì đó; lần trả 200 mà không đổi gì không tính) | `confirm_on_phone`, như `GET` |
| `POST /api/cleanup/auto/run` `{}` | chạy lịch dọn rác ngay trên chính máy này, không bao giờ trên máy SSH; bỏ qua khoảng cách, thời gian chờ sau khi mở và kiểm tra pin, nhưng vẫn đếm ngược có thông báo chạy thử trước khi xoá; bản ghi mang id thiết bị. Trả 202 `{run, starts_in, after_scan_and_pick: true}`: `starts_in` là số giây đếm ngược mà máy tính sẽ chạy thật, và việc đếm ngược chỉ bắt đầu sau khi quét xong và AI chọn xong. Nếu máy tính không trả lời kịp (504), khoá chạy vẫn được giữ cho tới khi lần chạy đó, nếu có bắt đầu muộn, kết thúc. Từ chối: 409 `{reason}` với `schedule_off` (lịch tắt), `not_confirmed`, `busy`, `countdown`, `drawer_open`, `other_process`, `not_local`; 429 `too_soon` (30 giây, chỉ tính lần đã chạy) | `confirm_on_phone`, như `GET` |
| `POST /api/cleanup/auto/cancel` `{run}` | huỷ lần tự dọn rác `run`, kể cả một lần dọn tiến trình rác, ở bất cứ bước nào (quét, AI chọn, đếm ngược, xoá) và ở cửa sổ nào, kể cả lần dọn sau khi quét mà người ở máy tính bắt đầu hay lần chạy theo lịch; trả `{cancelled: true, run}`; 409 `nothing_running` khi không có hay id khác. Không có cooldown. `POST /api/cleanup/cancel` vẫn chỉ dừng đếm ngược của chính điện thoại | `confirm_on_phone`, như `GET` |
| `POST /api/cleanup/junk` `{every_minutes?, docker?: false, confirm?}` | đổi dọn tiến trình rác. Tắt (`every_minutes: 0`), `docker: false` và đổi `every_minutes` (0 hoặc 15 đến 10080) có hiệu lực ngay, trả 200 `{junk}`. `docker: true`: 403 `docker_at_computer`, dừng container Docker chỉ bật được trong Cài đặt > Dọn rác trên máy tính. Bật lịch mà điện thoại này (theo `Device.id`) chưa từng xác nhận: 409 `{confirm_needed: true, nonce, scopes: ["schedule"], text: {title, stops, never}, expires_in: 120}`, không ghi gì; gửi lại cùng body với `confirm: nonce` thì máy tính ghi dấu xác nhận của thiết bị đó, bật lịch và ghi config. Nonce như của `/api/cleanup/auto`, nhưng là bộ riêng. Điện thoại đã xác nhận trước đó bật lại ngay. 429 `too_soon` (30 giây, chỉ tính lần đã đổi gì đó) | `confirm_on_phone`, như `GET` |
| `POST /api/cleanup/junk/run` `{}` | tìm tiến trình rác ngay trên chính máy này, chỉ dừng tiến trình, không bao giờ dừng container; bản ghi mang id thiết bị. Trả 202 `{started: true, second_look_secs: 60}`: lần xem thứ hai sau 60 giây; nếu lần xem đầu thấy gì thì lần chạy mới nhận id và hiện trong `junk.running`, không thấy gì thì kết thúc không có bản ghi (`junk.last_finished` đổi). Từ chối: 409 `{reason}` với `schedule_off`, `not_confirmed`, `busy`, `other_process`, `not_local`, `runs_as_root`, `unsupported`; 429 `too_soon` (30 giây, chỉ tính lần đã chạy). Huỷ bằng `POST /api/cleanup/auto/cancel` | `confirm_on_phone`, như `GET` |
| `GET /api/wake-info` | `{"wake": {mac, broadcast}}` của card mạng OFA đang lắng nghe, hoặc `{"wake": null}` (Tailscale, loopback, Windows): cho máy đã ghép trước khi có `device.wake` | đã ghép |
| `GET /api/health` | CPU, RAM và ổ đĩa của máy này: `cpu` (%, `null` nếu chưa đo được), `memory` `{used, total, percent}`, `disk` `{available, total, percent}` của ổ chứa thư mục home (byte), `cores`, và `warn` `{cpu, memory, disk}` là ngưỡng cảnh báo (75, 80, 80). Không dựa vào thanh trạng thái: mỗi yêu cầu tự đo trên luồng của nó, không bao giờ trên luồng giao diện; các yêu cầu cách nhau dưới 2 giây dùng chung một lần đo, nên số lần đo không tăng theo số điện thoại. Đo lỗi thì 503 `unavailable`. Phản hồi cỡ cố định | chỉ cần token |
| `GET /api/pr` | pull request của workspace đang focus, đọc từ bộ nhớ đệm PR mà cửa sổ máy tính đã giữ (không gọi GitHub, không bắt đầu tra cứu): `number`, `url`, `title` (tối đa 200 ký tự), `state` (`open`, `draft`, `merged`, `closed`), `head`, `base`, `review` (`approved`, `changes_requested`, `review_required`, `none`), `counts` `{passed, failed, pending, skipped}` tính trên mọi check, `checks` (tối đa 50, check lỗi rồi check đang chạy xếp trước; mỗi mục `{name, outcome, url?}`, `url` chỉ có khi là liên kết https tới log), `checks_truncated`, `head_oid` (commit đầu nhánh mà merge sẽ ghim), `merge_methods` (những cách repository cho phép), `mergeable`, `merge_block` (lý do chưa merge được: `review_required`, `changes_requested`, `conflicts`, `behind`, `draft`, `checking`, `closed`, `blocked`, hoặc `null`), `allow_merge`; mỗi check có thêm `log` (máy tính đọc được log Actions của nó). Là `null` khi chưa có PR hoặc bộ nhớ đệm chưa tra cứu. Chỉ cần token, không cần `allow_terminal`: đây là siêu dữ liệu chỉ đọc cùng loại với tên workspace trong `/api/agents`, còn thứ cần cổng terminal là nhập liệu và nội dung mã | đã ghép |
| `GET /api/changes` | các thay đổi chưa commit của workspace đang focus: từng tệp với số dòng +/− và diff (tối đa 300 tệp, 4000 dòng) | như terminal |
| `POST /api/changes/scope` | xem diff theo phạm vi `{"against": REV}` hoặc `{"commit": REV}` (cùng giới hạn với `GET /api/changes`) | như terminal |
| `POST /api/lessons` | thêm (`text`, `kind`), ghim (`number`, `pinned`), sửa (`number`, `text`), hoặc xoá (`number`, `forget: true`) bài học của kho đang focus | mã bảo mật |
| `GET /api/agents/{pane_id}/last-reply` | câu trả lời cuối của agent Claude Code trong pane đó, để điện thoại đọc to: `{pane_id, id, text, truncated, timestamp, server_time_ms}`. Daemon cho biết session của pane (`agent_session` của `pane.get`), văn bản lấy từ transcript trong `~/.claude/projects` (đường dẫn phải nằm trong thư mục đó sau khi theo symlink; chỉ đọc 1 MiB cuối, chạy ở luồng HTTP, không phải luồng giao diện). Chỉ lấy khối `text` của lượt trả lời sau lời nhắn cuối, bỏ `thinking`/`tool_use`/sidechain/lỗi API, bỏ ký tự điều khiển, cắt còn 2 KiB (`truncated`). `id` và `timestamp` (RFC 3339) để điện thoại không đọc lại một câu và bỏ câu cũ hơn lượt vừa chạy; `server_time_ms` là đồng hồ máy tính. Pane id nằm trong đường dẫn (chữ, số, `:` `-` `_` `.`, tối đa 128). `404 no_reply`: không phải Claude, không có transcript hoặc chưa có văn bản; `409`: phiên ở máy khác (SSH/WSL) | như terminal |
| `POST /api/agents/peek` `{panes: [{host_id?, pane_id, known?}]}` | vài dòng cuối trên màn hình của các agent mà máy tính đang liệt kê, cho lưới agent của điện thoại: `{panes: [{host_id?, pane_id, ...}]}` theo đúng thứ tự gửi, mỗi pane là một trong `{rev, rows}`, `{rev, unchanged: true}` (khi `known` bằng `rev` đang có), `{deferred: true}` (hỏi lại sau) hoặc `{unavailable: "remote_host"|"no_socket"|"gone"|"ambiguous"|"unsupported"|"failed"}`. `rev` là chuỗi (một u64, số JSON sẽ mất chính xác), đổi chỉ khi các dòng đổi. Tối đa 12 pane, pane id như Herdr tạo; một pane id có ở hai máy mà không có `host_id` là `ambiguous`. Cửa sổ chỉ cho biết pane ở đâu; màn hình đọc bằng `pane.read` (chỉ phần đang thấy, không đổi focus hay cuộn) qua API socket cục bộ của daemon trên luồng HTTP, lần lượt, trong 2,5 giây mỗi yêu cầu tính từ lúc cửa sổ trả lời (còn lại `deferred`), mỗi lần đọc tối đa 0,5 giây; một máy không kết nối được hoặc không trả lời trong lần đọc đó thì pane ấy và các pane còn lại của máy đó là `failed`, các máy khác vẫn đọc tiếp. Màn hình được đệm 2 giây cho mọi điện thoại và vẫn được trả khi còn trong bộ đệm. Mỗi pane tối đa 16 dòng, 2 KiB; tổng các dòng của cả trả lời tối đa 24 KiB, đủ cho 12 pane đầy (quá thì `deferred`). Máy SSH/WSL: `remote_host`; socket không theo tên chuẩn `*-client.sock`: `no_socket`; `failed`: lần đọc này lỗi. `405` với GET; OFA cũ trả `404`, không có cửa sổ thì `504 unavailable` (điện thoại chỉ hiện trạng thái) | như terminal |
| `GET /api/agents/{pane_id}/prompt`, `POST /api/agents/{pane_id}/prompt` `{question, number, label, text?}` | menu đánh số mà agent đang chờ (câu hỏi của Claude Code, hỏi quyền, phê duyệt của Codex), đọc từ các ô của pane mà cửa sổ máy tính đang giữ: `{"prompt": {"question": [...], "choices": [{"number", "label", "detail"?, "text"?}], "selected", "step"?}}`, hoặc `{"prompt": null}` khi không có menu. `step` (tuỳ chọn, máy cũ không gửi) chỉ có khi Claude Code hỏi nhiều câu một lúc (thanh tab `←  ☐ A  ☐ B  ✔ Submit  →`): `{"index"?, "total", "header"?, "review"?}`, với `index` (từ 1) là câu đang hiện (đoán là câu đầu chưa trả lời, vì tab đang chọn chỉ khác màu), `total` là số câu không tính Submit, `review: true` ở màn xem lại có `Submit answers` / `Cancel`. `auto_continue_secs` (tuỳ chọn) là số giây còn lại khi màn hình Claude Code đếm ngược "auto-continue in Ns"; chỉ để hiện, máy không bao giờ gửi phím "stay". Ở câu thuộc nhóm nhiều câu, máy cố gắng (không bảo đảm) gửi phím di chuyển, chữ (nếu có) và Enter thành các lần riêng, chỉ một Enter, không gõ nhãn. Sau một câu trả lời, cùng câu hỏi đó (cùng các dòng) bị từ chối `409` trong khoảng 5 giây dù màn hình đã vẽ lại, để Enter thứ hai không rơi vào câu kế tiếp. Chỉ nhận menu có đúng một lựa chọn được đánh dấu (`❯`, `›`, `>`), nên danh sách đánh số trong câu trả lời không bị coi là menu; tối đa 12 lựa chọn, 8 dòng câu hỏi, 400 ký tự mỗi dòng. `POST` gửi lại toàn bộ câu hỏi đã hiện và lựa chọn (số và nhãn); máy đọc lại màn hình rồi mới bấm Lên/Xuống tới lựa chọn và Enter, trả `{"queued": true}`. `409` khi câu hỏi hay lựa chọn đã đổi (`The question changed; look again.`), khi đã trả lời màn hình đó rồi, khi lựa chọn cần chữ (`text: true`, ví dụ `Type something`) mà thiếu `text` một dòng tối đa 4 KiB, hoặc khi pane không phải pane đang focus (`Focus that agent on the computer first.`). Pane id như `last-reply`. Không có lệnh `ofa` tương ứng: trả lời hỏi quyền là một xác nhận | như terminal |
| `POST /api/share` `{port}`, `POST /api/unshare` `{port}` | mở một trang web của máy này cho đúng điện thoại đã hỏi: relay TCP từ địa chỉ điều khiển từ xa tới `localhost:<port>`. Relay thuộc về điện thoại đã ghép (theo device id) đã mở nó: điện thoại khác mở lại cổng đó nhận 409, đóng nhận 403 (`Another phone opened that page`). Chính điện thoại đó mở lại từ địa chỉ mới thì relay giữ cổng công khai, chuyển sang địa chỉ mới và cắt kết nối từ địa chỉ cũ. Relay của điện thoại đã bị quên (tự bỏ ghép, hoặc Revoke trên máy tính) đóng trong vòng 2 giây và cắt mọi kết nối của nó. Ghép lại cấp device id mới; nếu lần ghép cũ vẫn còn trong danh sách thì relay cũ vẫn thuộc về nó và chặn trang đó (409) tới khi Revoke lần ghép cũ hoặc relay tự đóng. Kết nối từ địa chỉ khác bị từ chối; relay là TCP thô nên hai điện thoại sau cùng một địa chỉ nguồn (ví dụ subnet router của Tailscale đổi địa chỉ) không phân biệt được. Tự đóng sau 10 phút không dùng; tối đa 4 | như terminal |
| `POST /api/usage/refresh` | đọc lại usage; `overview` có thêm `usage`, `claude` (model, effort, advisor, context như thanh trạng thái) và `context_percent` (0..100 hoặc null) | đã ghép |
| `GET /api/pr/log/<index>` | phần cuối log của check thứ `index` (đếm từ 0) trong danh sách `checks` mà `/api/pr` đã gửi: `{check, excerpt, truncated}`. `excerpt` tối đa 8 KiB, kết thúc ở dòng `##[error]` cuối cùng (hoặc cuối log), đã bỏ dấu thời gian, màu và ký tự điều khiển; `truncated` là có phần log bị lược. Chỉ check có `log: true` (job GitHub Actions `https://github.com/<owner>/<repo>/actions/runs/<run>/job/<job>` của chính repository của PR) mới đọc được; check khác, chỉ số ngoài danh sách: 404 `not_found`; chỉ số không phải số: 400. Điện thoại chỉ gửi chỉ số, không bao giờ gửi job hay URL, và token GitHub không rời máy tính: máy tính gửi token tới `api.github.com` rồi đọc log ở địa chỉ https nó chuyển hướng tới mà không kèm token. Đọc trên luồng HTTP (tối đa 20 giây mỗi yêu cầu), mỗi lúc một lần (503 `busy`); log dài quá 64 MiB bị từ chối (502 `github`) | như terminal: log CI của repository riêng tư có thể lộ nhiều như một diff |
| `POST /api/pr/merge` `{head, method}` | merge PR đang focus: `head` là commit (40 hoặc 64 ký tự hex) điện thoại đã hiện, `method` là `merge`, `squash` hoặc `rebase`. Trả `{merged, number, message}`; `merged` là `false` khi GitHub nhận nhưng chưa merge (merge queue). 403 `merge_disabled` khi `allow_merge` tắt; 409 `head_moved` khi nhánh đã đổi; 422 `not_mergeable` (kèm `reason`) hoặc `method_not_allowed`; 409 `merge_running` khi đang có một lần merge; 409 `not_followed` khi cửa sổ máy tính không theo PR này; 403 `policy` khi chính sách công ty từ chối; 502 `github` kèm lý do của GitHub. Merge đi qua đúng kiểm tra `policy` mà hộp thoại merge trên máy tính dùng, chỉ gửi một lần, không bao giờ thử lại; máy tính hiện thông báo `Merged #12 from <điện thoại>` | đã ghép |
| `POST /api/profile` `{name}` | chuyển profile claude-swap; `overview` có thêm `profiles` và `pane_profile` (profile mà agent Claude đang focus chạy dưới, null khi không biết); mỗi mục của `agents` trên máy này có thể có `profile` (bỏ trống khi chưa biết; chỉ lấy từ bộ nhớ đệm, không tự đọc). Chỉ endpoint daemon cục bộ mới có `pane_profile`; khi đang chọn host từ xa, điện thoại hiện profile `current` của máy này. Agent đang focus được đọc trên một luồng riêng, overview chờ tối đa 2,5 giây, giữ 10 giây; thư mục cấu hình chỉ đọc được từ tiến trình `claude` trên Linux, nơi khác chỉ biết qua bản ghi khởi chạy hoặc đường dẫn transcript | đã ghép |
| `GET /api/claude/commands` | danh mục lệnh claude-swap (`/profile`), `/mods` và `/tutien` mà điện thoại gõ được: `{version, groups: [{id, label, prefix, rows}]}`; mỗi hàng có `id`, `label`, `section`, `template`, `slots` (mỗi ô `{name, kind}`: `choice` kèm `options`, `number` kèm `min`/`max`, `word`, `profile_name`, `prose` kèm `max`, `custom` kèm `max`), `danger` (`none`, `confirm`, `destructive`), `idle_only` và `surface` (`inline` hoặc `pane_interactive`: mở bảng chọn trong pane). Lệnh chỉ chạy được trên máy tính (mở trang web, mở thư mục, sao chép hay xử lý chữ đang chọn) không có trong danh mục. Header `X-OFA-Lang: vi` trả nhãn tiếng Việt. `version` đổi mỗi khi một hàng đổi. Sai method trả 405 `method` (cả ba route) | như terminal |
| `POST /api/claude/commands/preview` `{id, slots, pane_id, host_id?}` | máy tính dựng chữ của lệnh, kiểm tra từng giá trị (từ chỉ gồm `[A-Za-z0-9._-]`, không bắt đầu bằng `-`, không phải tên lệnh con; prose một dòng, không có `"` `\` `@`; hàng Custom tách theo dấu cách ASCII) và kiểm tra pane là Claude đang không hỏi gì (lệnh `idle_only` còn cần agent rảnh). Trả `{text, danger, host, host_id, tab, idle_only, token}`; chưa gõ gì. `token` 128 bit, dùng một lần, hết hạn sau 60 giây, gắn với host, boot và tab của pane. Lệnh có `danger` khác `none` phải có `host_id`. Lỗi: 400 `bad_command`, `bad_request`, `host_required`; 403 `excluded` (lệnh mang token hay bí mật, không bao giờ gõ), `host_desktop`; 404 `unknown_command`; 409 `not_claude`, `agent_blocked`, `agent_busy`, `refused`; 503 `unavailable` (không tạo được token), `busy`; 504 `unavailable` (cửa sổ không trả lời kịp) | như terminal |
| `POST /api/claude/commands/send` `{token, confirmed}` | gõ đúng chữ đã xem trước vào pane đó, rồi Enter sau 150 ms trên luồng HTTP; `confirmed: true` bắt buộc khi `danger` khác `none`, nếu thiếu thì token cũng đã bị dùng và phải xem trước lại (điện thoại hiện xác nhận ghi host, tab và đúng chữ; đỏ khi `destructive` hay hàng tuỳ chỉnh). Trả `{text}`. Token bị lấy ra trước mọi việc khác, nên gửi lại không bao giờ gõ hai lần. Lỗi: 400 `bad_request`, `confirm_required`; 404 `unknown_token` (đã dùng hoặc hết hạn: lệnh có thể đã được gõ, xem pane trước); 409 `stale_preview` (daemon khởi động lại hoặc pane sang tab khác: xem trước lại), `not_claude`, `agent_blocked`, `agent_busy`, `refused`; 500 `partly_typed` (chữ đã nằm trong ô nhập của Claude mà chưa Enter: xoá ở đó; cũng trả khi cửa sổ không trả lời kịp lúc gõ chữ, vì chữ có thể vẫn tới); 503 `busy`. Điện thoại không bao giờ tự gửi lại | như terminal |

Chọn agent trên điện thoại đổi luôn pane đang focus trên máy tính, vì terminal trên
điện thoại là bản sao của pane đó. Chuyển profile đổi tài khoản mọi Claude Code trên
máy dùng từ lần chạy sau.

## App Android

`android/` là app native dùng cùng API này: ghép đôi bằng QR, tổng quan, hàng chờ,
agent, terminal (gõ tiếng Việt được), lệnh claude-swap, /mods và /tutien (nhóm Profile, Mods, Tu tiên trong menu bên trái) và dừng khẩn cấp. Cách build xem
`android/README.md`.

Khi bật bong bóng, app Android theo dõi mọi máy đã ghép đôi (màn hình bật, app ở nền) và báo
bằng thông báo có nút: proposal mới có **Từ chối** (và **Duyệt** khi máy bật `allow_approve`),
agent bị chặn có **Trả lời** (cần desktop có trường `state_seq`, `allow_terminal`, và địa chỉ không
đòi terminal secret) cùng **Mở**. Mọi nút đều cần điện thoại đã mở khoá. Trước khi gõ, điện thoại kiểm tra agent vẫn chờ
đúng câu hỏi đó; nếu hai câu hỏi nối tiếp nhau rất nhanh, nên mở app để trả lời.

**Đọc to câu trả lời** (Settings, mặc định tắt): khi app đang ở trước và agent đang xem chuyển từ
`working` sang `done`/`idle` (`state_seq` tăng), điện thoại gọi `GET /api/agents/{pane_id}/last-reply`
một lần (thử lại tối đa 3 lần cách 500 ms nếu transcript ghi chậm hoặc trả về câu của lượt trước) rồi
đọc bằng `TextToSpeech` theo ngôn ngữ của app; nút **Dừng đọc** hiện khi đang đọc. Chỉ agent Claude
Code trên chính máy này, cần `allow_terminal` (và secret nếu địa chỉ đòi). Không đọc khi khoá app đang
che, khi app ra nền, khi đang gọi điện; thiếu giọng đọc cho ngôn ngữ của app thì báo và tự tắt.

**Câu hỏi của agent**: khi agent đang focus bị chặn (hoặc màn hình có các lựa chọn đánh số), điện thoại gọi
`GET /api/agents/{pane_id}/prompt` và hiện câu hỏi cùng các lựa chọn (kèm mô tả) phía trên ô nhập; chạm một lựa
chọn là trả lời. Lựa chọn nhận chữ mở ô nhập một dòng. Khi máy trả `409` (câu hỏi đã đổi), app báo và đọc lại.
Máy tính chưa có route này trả `404`: app giữ các nút số như trước.

**Lọc và sắp xếp agent**: tab Agent có các chip `Tất cả / Cần bạn / Đang chạy / Xong` và cách sắp xếp
`Cần tôi trước / Tên / Gần đây` (theo `state_seq`); agent có sao luôn đứng đầu. Đầu danh sách hiện số agent
`xong` kèm chấm màu nhấn. "Xong" là trạng thái `done` của Herdr, mất khi agent được xem trên bất kỳ máy nào,
nên mọi máy thấy cùng một con số; điện thoại không giữ sổ "đã đọc" riêng. Lựa chọn được lưu trong tệp `look`
(giá trị mặc định không được lưu).

Trên thẻ máy, khi máy không trả lời mà đã có `wake` (và không đi qua Tailscale), app hiện nút
**Đánh thức**: gửi gói magic 102 byte (UDP broadcast, cổng 9) rồi chờ tối đa 60 giây cho máy trả
lời và kết nối lại. Chỉ hoạt động khi điện thoại cùng mạng nội bộ với máy tính, và máy phải bật
Wake-on-LAN trong BIOS và card mạng; app nói rõ điều này trên giao diện.

## Tự khởi động lại

Khi điều khiển từ xa đang bật, OFA tự hỏi máy chủ của chính nó mỗi 15 giây (`GET /` trên
địa chỉ đang nghe, không tính vào giới hạn đăng nhập sai). Ba lần hỏi liền mà không có trả lời
(hoặc thấy luồng nghe đã dừng) thì OFA khởi động lại máy chủ với đúng cài đặt đang chạy, chờ 5, 10, 20, 40,
60, 60 giây giữa các lần, và báo một dòng thông báo. Sau sáu lần không được, OFA dừng thử và báo
mở cửa sổ **Điều khiển từ xa** để xem lý do. Nó không chạy khi lần lưu cài đặt gần nhất bị lỗi
hoặc khi cửa sổ **Điều khiển từ xa** đang mở (lúc ghép đôi); tắt điều khiển từ xa hay đổi cài
đặt thì bắt đầu đếm lại.

## Trước khi đăng nhập (`ofa --headless`)

OFA chạy bằng `ofa --headless` (dịch vụ lúc khởi động, Linux) đọc trạng thái đăng nhập từ
logind (`/run/systemd/users/<uid>` và phiên `DISPLAY` của nó), mỗi 5 giây, ở một luồng riêng.
Chỉ một phiên đồ họa (`x11`, `wayland`) đang hoạt động của chính người dùng đó mới tính là đã
đăng nhập; không gì điện thoại gửi, kể cả `app show`, đổi được trạng thái này. Khi chưa đăng nhập:

- Chỉ các route đánh dấu trước đăng nhập trả lời: đọc, gõ terminal, dispatch, dừng autopilot,
  bỏ ghép đôi. Mọi route khác trả `503 waiting_for_login`, kể cả một đường dẫn hỏi bằng phương
  thức không có dòng nào trong bảng.
- `/api/command` chỉ chạy các lệnh tác động lên pane, tab và workspace của Herdr. Lệnh mở cửa
  sổ, popup hay hộp thoại trên máy (`palette`, `new_worktree`, `settings`, ...) trả
  `waiting_for_login`.
- `/api/pair` chỉ nhận mã cấp qua SSH (`ofa remote pair-code`) trên listener peer; mã trên màn
  hình bị coi là sai.
- Lịch dọn dẹp tự động vẫn chạy như thường.

Mọi thao tác ghi (POST) và mọi lần ghép đôi khi chưa đăng nhập, cùng mỗi lần cấp mã bằng
`ofa remote pair-code`, được giữ trong bộ nhớ (tối đa 200 dòng: giờ, thiết bị, route hoặc tên
lệnh, mã trả lời; không giữ chữ gõ vào terminal hay mã ghép đôi). Cửa sổ đầu tiên mở sau khi
đăng nhập hiện một thông báo liệt kê 5 dòng mới nhất và đếm phần còn lại; toàn bộ danh sách
được ghi vào journal (`tracing`).

`/api/overview` khi đó có thêm `"login": "waiting"`: app điện thoại hiện "Đang chờ đăng nhập"
ở đầu dòng thứ hai của header, và nói rõ lý do khi một thao tác bị từ chối vì chờ đăng nhập.

OFA mở bình thường (có màn hình) không bao giờ chờ đăng nhập.

**Bật khởi động cùng máy.** Settings > Remote control > Khởi động cùng máy (Linux), hoặc
`ofa autostart enable` (chỉ mở hộp xác nhận đó). Gói .deb đã cài unit
`/usr/share/systemd/user/ofa.service` ở trạng thái tắt; bản cài khác được ghi
`~/.config/systemd/user/ofa.service` chạy chính chương trình đó (hoặc `$APPIMAGE`). Bật chỉ chạy
`systemctl --user enable`, không `--now`. Hộp xác nhận nêu rủi ro và có công tắc "Cho phép điều
khiển từ xa trước khi đăng nhập" (mặc định bật). Xác nhận và công tắc được lưu ở
`<state_dir>/autostart.json`; unit bật tay bằng `systemctl` vẫn chạy nhưng điều khiển từ xa chờ
đăng nhập. Khi công tắc tắt, trước đăng nhập chỉ `/api/health` trả lời, kể cả ghép đôi. Tắt khởi
động cùng máy thì dịch vụ đang chạy dừng ở lần đăng xuất hoặc khởi động lại tới; "Dừng dịch vụ nền
ngay" là nút riêng (`systemctl --user stop`). Không có linger thì lần đăng xuất cuối kết thúc
`user@.service` và cả Herdr; `ofa autostart status` và Settings nhắc lệnh `loginctl enable-linger`,
OFA không tự chạy. Thư mục home mã hóa không được hỗ trợ.

**Chuyển sang màn hình khi đăng nhập.** Khi người dùng đăng nhập và chạy `ofa` (từ menu hay
autostart), lần chạy đó gửi `app show` kèm `WAYLAND_DISPLAY`, `DISPLAY`, `XDG_RUNTIME_DIR`,
`DBUS_SESSION_BUS_ADDRESS` (chỉ các biến này, mỗi giá trị tối đa 4096 byte) cho OFA headless qua
control socket rồi thoát, trước khi mở cổng nào. OFA headless chờ logind báo đã đăng nhập
(tối đa 15 giây), thử màn hình ở luồng nền (Wayland `wl_display.sync` hoặc bắt tay X11, hạn 5
giây), rồi mới đóng cửa sổ headless và mở lại trên màn hình. Thử thất bại thì nó ở nguyên chế
độ cũ; chuyển thất bại thì mở lại ở chế độ cũ và báo lỗi. Trong lúc chuyển, các cuộc gọi từ xa
(trừ `/api/health`) nhận `503 switching` với `retry_after_ms`.

Dưới service, Quit, `ofa app quit` và đóng cửa sổ cuối đưa OFA về headless chứ không thoát; khi
logind báo phiên đang đăng xuất (`closing`), OFA cũng tự về headless. Dừng hẳn service là việc
riêng (`systemctl --user stop`).

## Chưa có

App native iOS, relay qua Internet, TLS, và chọn agent riêng để xem terminal từ
điện thoại (hiện chỉ có tab đang focus). Điện thoại không thể quét mã của máy tính ngược
lại: mã QR chỉ đi từ máy tính sang điện thoại.

## Appearance

The gear in the phone page's header opens Settings: light, dark or follow the
system; five colour themes (teal, indigo, sunset, forest, rose); and English,
Vietnamese or follow the browser. Choices live in the phone's `localStorage`
only. Buttons carry an icon and a role colour: green approves, red rejects or
stops, blue opens, purple bookmarks, amber forgets.
