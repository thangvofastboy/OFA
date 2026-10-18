# Điều khiển từ xa bằng điện thoại

OFA tự phục vụ một web app (PWA) nhỏ. Mở nó trên điện thoại để xem OFA đang làm
gì, từ chối hoặc (nếu bạn cho phép) duyệt các đề xuất của autopilot, và dừng khẩn
cấp. Không có máy chủ trung gian, không có tài khoản, không có app store.

## Bật

Remote control **tắt mặc định**. Bật bằng tệp `ofa-remote.toml` đặt cạnh
`config-gpui.toml` (thường là `~/.config/herdr/ofa-remote.toml`), rồi khởi động lại
OFA:

```toml
enabled = true
bind = "100.101.102.103"   # địa chỉ Tailscale hoặc IP mạng nội bộ của máy này
port = 7878                # mặc định 7878
allow_approve = false      # true: điện thoại được phép duyệt (xem "Quyền")
allowed_hosts = ["mac.tail1234.ts.net"]   # tên máy thêm vào, vd MagicDNS
```

`bind` chỉ được là máy này (`127.0.0.1`, `::1`), mạng riêng (`10/8`, `172.16/12`,
`192.168/16`, `169.254/16`, `fc00::/7`, `fe80::/10`) hoặc Tailscale (`100.64/10`).
Địa chỉ công khai và `0.0.0.0`/`::` bị từ chối khi nạp tệp, nên OFA không tự mở ra
Internet. Mặc định `127.0.0.1` chỉ truy cập được từ chính máy tính.

`ofa remote` cho biết trạng thái; `ofa remote open` mở cửa sổ **Điều khiển từ xa**.

## Ghép đôi

1. Chạy `ofa remote open` (hoặc mở cửa sổ từ app) và bấm **Tạo mã ghép đôi mới**.
2. Trên điện thoại mở `http://<bind>:<port>` (cùng mạng hoặc cùng tailnet).
3. Nhập mã sáu số hiện trong cửa sổ OFA và đặt tên cho điện thoại.

Mã chỉ hiện trong cửa sổ OFA, không bao giờ in ra dòng lệnh để agent không đọc
được; có hiệu lực hai phút và năm lần thử. Điện thoại nhận một token ngẫu nhiên
(lưu trong `localStorage` của trình duyệt); OFA chỉ giữ **SHA-256** của nó trong
`remote-devices.json` (thư mục trạng thái), tối đa 8 điện thoại. Gỡ từng điện thoại
hoặc tất cả trong cửa sổ, hoặc bấm **Quên điện thoại này** trên điện thoại.

Có thể "Thêm vào màn hình chính" để dùng như app.

## Điện thoại làm được gì

| Việc | Điều kiện |
| --- | --- |
| Xem công ty, chế độ autopilot, số đề xuất đang chờ, kế hoạch gần nhất | đã ghép |
| Xem hàng chờ duyệt và trạng thái các workspace/agent | đã ghép |
| Từ chối đề xuất | đã ghép |
| Dừng khẩn cấp (tắt mọi autopilot, xóa hàng chờ) | đã ghép |
| **Duyệt** đề xuất | `allow_approve = true` |

Duyệt từ điện thoại đi qua đúng đường duyệt của cửa sổ Autopilot: hành động chạy
với tư cách bạn, qua quyền của công ty (`policy`), nên `deny`, vai trò, ngân sách và
cổng review vẫn áp dụng. Điện thoại **không** mở shell, không đọc terminal, không gửi
prompt cho agent.

## Bảo mật

- **Không mã hóa trên mạng thường.** Giao thức là HTTP thuần: ai nghe được mạng Wi-Fi
  thấy được token. Qua Tailscale thì lưu lượng đã được WireGuard mã hóa; hãy bind vào
  địa chỉ Tailscale khi có thể.
- Mỗi yêu cầu phải có `Host` hợp lệ (địa chỉ trong dải cho phép, `localhost` hoặc
  `allowed_hosts`, đúng cổng), chặn DNS rebinding từ trang web khác. Yêu cầu thay đổi
  trạng thái phải là JSON và có `X-OFA-Remote: 1`, chặn form từ trang khác. Không có
  CORS.
- Mười lần ghép sai hoặc token sai trong một phút khóa mọi yêu cầu API trong một phút.
- Trang web đặt nội dung bằng `textContent`, CSP chặn script/style nội tuyến và mọi
  origin khác.
- Server giới hạn kích thước đầu, thân và thời gian đọc yêu cầu, tối đa 16 kết nối cùng
  lúc, không keep-alive.
- Agent chạy cùng tài khoản hệ điều hành đọc được `remote-devices.json` nhưng chỉ thấy
  hash. Một agent đã chiếm được token (ví dụ đọc `localStorage` của trình duyệt) sẽ
  hành động như điện thoại: vì vậy `allow_approve` mặc định tắt.

## Chưa có

App native iOS/Android, relay qua Internet, TLS, và gửi prompt hay xem terminal từ
điện thoại.
