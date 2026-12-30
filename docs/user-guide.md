# 📖 Cẩm Nang Hướng Dẫn Sử Dụng Toàn Diện OFA

Chào mừng bạn đến với **OFA** — Native AI-assisted Terminal & Multi-Agent Workspace Orchestrator thế hệ mới. Được xây dựng trên nền tảng Rust và GPU-accelerated engine GPUI, OFA đem lại trải nghiệm dòng lệnh vẽ trực tiếp qua GPU kết hợp cùng khả năng điều phối đội ngũ AI Agent chuyên nghiệp.

---

## 📑 Mục Lục
1. [🌟 Tổng Quan Kiến Trúc & Cài Đặt](#1--tổng-quan-kiến-trúc--cài-đặt)
2. [🎨 Giao Diện Kính Lỏng (Liquid Glass) & Hệ Thống Theme](#2--giao-diện-kính-lỏng-liquid-glass--hệ-thống-theme)
3. [💻 Quản Trị Terminal, Worktree & Không Gian Làm Việc](#3--quản-trị-terminal-worktree--không-gian-làm-việc)
4. [🤖 Trợ Lý AI, Bàn Điều Phối & Đội Ngũ Agent (Orchestrator)](#4--trợ-lý-ai-bàn-điều-phối--đội-ngũ-agent-orchestrator)
5. [📱 Điều Khiển Từ Xa Di Động (Remote PWA) & Dịch Chuyển (Teleport)](#5--điều-khiển-từ-xa-di-động-remote-pwa--dịch-chuyển-teleport)
6. [📊 Tiện Ích Lập Trình Viên, Siêu Tính Năng & Giao Diện Đột Phá](#6--tiện-ích-lập-trình-viên-siêu-tính-năng--giao-diện-đột-phá)
7. [⚡ Bảng Tra Cứu Toàn Bộ Phím Tắt & Lệnh OFA CLI](#7--bảng-tra-cứu-toàn-bộ-phím-tắt--lệnh-ofa-cli)

---

## 1. 🌟 Tổng Quan Kiến Trúc & Cài Đặt

### 1.1. Nguyên Lý Thiết Kế: Decoupled Daemon & Client
- **Tiến trình độc lập hoàn toàn**: OFA kết nối trực tiếp đến daemon **Herdr** cục bộ thông qua Unix domain socket nhị phân (`herdr-client.sock`). 
- **Không bao giờ mất phiên làm việc**: Daemon Herdr nắm giữ toàn bộ trạng thái tiến trình terminal, shell và background agent. Đóng cửa sổ OFA, tắt máy ảo GUI hoặc khởi động lại client thì mọi tiến trình terminal và agent vẫn chạy ngầm liên tục mà không hề bị ngắt quãng.
- **Engine đồ họa GPUI**: Render trực tiếp bằng GPU, không sử dụng Electron hay web view nặng nề.

### 1.2. Hỗ Trợ Đa Ngôn Ngữ Song Ngữ (Việt / Anh)
- Toàn bộ giao diện hỗ trợ chuyển đổi tức thì giữa **Tiếng Việt** và **English** mà không cần khởi động lại ứng dụng.
- Cấu hình trong file `~/.config/herdr/config-gpui.local.toml`:
  ```toml
  language = "vi"   # hoặc "en"
  ```
- Hoặc chỉnh trực tiếp trong menu **Cài đặt (Settings) › Chung (General) › Ngôn ngữ (Language)**.

### 1.3. Khởi Chạy Ứng Dụng
```bash
# Khởi chạy bản release tối ưu hóa
just run

# Hoặc khởi chạy bản debug phục vụ phát triển
just run-debug

# Cài đặt trực tiếp vào thư mục binary của hệ thống (~/.cargo/bin)
just install
```

---

## 2. 🎨 Giao Diện Kính Lỏng (Liquid Glass) & Hệ Thống Theme

### 2.1. Phong Cách Liquid Glass Siêu Thực
- **Hệ số bo góc khí động học**: Được tính toán tỉ mỉ với tỷ lệ vàng (`PANEL = 16.0px`, `CONTROL = 10.0px`, `SMALL = 6.0px`) tạo cảm giác nguyên khối, liền mạch.
- **Nền mờ kính (Backdrop Blur)**: Cho phép nhìn xuyên thấu nhẹ hình nền desktop với hiệu ứng làm mờ quang học đa tầng.
  ```toml
  [backdrop]
  opacity = 0.85
  blur = true
  ```
- **Thanh Tab Strip phát quang**: Hiệu ứng chuyển động mờ kính khi di chuột và thanh gạch chân màu dạ quang (neon accent) đánh dấu tab đang hoạt động.
- **Chế độ tập trung (Zen Mode)**: Ẩn toàn bộ thanh tiêu đề và sidebar để bạn hoàn toàn tập trung vào nội dung terminal.

### 2.2. Hệ Thống Theme Xu Hướng & Retro
Chuyển đổi tức thì trong **Cài đặt › Giao diện** hoặc dùng lệnh `ofa theme "Tên Theme"`. Nhãn **Theme: …** trên bottom bar và lệnh **Themes** trong Command Palette đều mở thẳng trang này; rê chuột qua một theme để xem trước trên cửa sổ chính. Các theme cũ Deep Ocean Glass, Material Oceanic, Retro Synthwave 84 và Retro Amber CRT đã được bỏ vì trùng lặp hoặc màu khó dùng lâu; config còn ghi tên chúng sẽ tự dùng Midnight Navy, One Dark, Tokyo Night và Gruvbox Dark:
1. 🌊 **`Kanagawa Wave`**: Tông màu nghệ thuật sóng biển Nhật Bản cổ điển, dịu mắt và thanh lịch cho ngày làm việc dài.
2. 🖤 **`Vesper`**: Nền đen OLED tuyền tối giản với điểm nhấn vàng cam ấm cúng.
3. ⬛ **`Graphite`**: Theme cho code và terminal dùng cả ngày: các lớp xám trung tính (không ngả xanh navy), sidebar cùng màu nền, hai mức chữ xám dễ phân biệt, một màu nhấn xanh trời chỉ cho thứ đang chọn; xanh lá dành cho thứ đang chạy/đạt, đỏ cho thứ lỗi.
4. 🌌 **`Midnight Navy`**: Cùng bố cục với Graphite nhưng chủ đạo xanh navy đậm: các lớp nền xanh thẫm tăng dần độ sáng, chữ xám xanh dịu, màu nhấn xanh da trời sáng cho thứ đang chọn.
5. 🤍 **`Porcelain`**: Theme sáng cùng tinh thần: nền trắng ngà ấm, chữ gần đen với tông xám đậm thứ hai, màu nhấn xanh dương đậm.

- **Nút:** các nút hành động trong Settings, Orchestrator, Autopilot, Remote, cửa sổ Log và khung chat là nút trung tính: chữ màu thường trên nền panel, viền mờ, sáng hơn một bậc khi rê chuột. Màu nhấn chỉ dành cho nút chính của mỗi màn và mục đang chọn. Nút không thể hoàn tác (Remove, Uninstall, Forget, Emergency stop) có chữ đỏ trên nền đỏ nhạt.
- **Theme Default:** bảng màu Navy của app Android: nền `#070d1c`, các lớp panel sáng dần lên một bậc (`#0d1830`, `#152443`) thay vì đổ bóng, màu nhấn xanh lam `#4f7be8`. App Android (theme Navy) và web app điện thoại ở chế độ tối dùng đúng bảng màu này.
- **Tự cập nhật khi mở app:** mặc định, mỗi lần mở app nếu có bản OFA mới thì app tự tải, cài và khởi động lại vào bản mới, miễn là xong trong khoảng một phút sau khi mở (mạng chậm hơn thì chỉ tải về và chờ bạn bấm cài hoặc lần mở sau); các lần kiểm tra định kỳ sau đó chỉ tải về sẵn, không tự khởi động lại giữa lúc đang làm (`[updates] auto`). **Settings › General › Updates** còn hai công tắc, mặc định bật: **Tự cập nhật Herdr khi mở app** (chạy `herdr update` khi Herdr có bản mới; các terminal vẫn chạy trong daemon, nhưng cần khởi động lại daemon để dùng bản mới) và **Tự cập nhật extension khi mở app** (plugin Herdr và Claude Code).
- **Ít trang Settings hơn:** danh sách trang Settings gọn còn 12 mục: **Linear** và **Discord** nằm ngay trong trang **Integrations** (bên dưới danh sách agent), **Extensions** nằm trong trang **Plugins**. Ô tìm kiếm trong Settings vẫn đưa thẳng tới từng mục như trước.
- **Bố cục sidebar:** **Settings › Sidebar › Layout preset** (và View › Layout) chỉ còn 5 lựa chọn: **Cổ điển**, Superset, Orca, Minimal, Devices. Khi chọn Cổ điển, hai dòng **Độ dày** (Gọn / Bình thường / Thoáng) và **Kiểu dòng** (Phẳng / Bo tròn) thay cho 6 biến thể cũ; các giá trị `layout` cũ như `compact-rounded` vẫn đọc được.
- **Độ bo góc:** **Settings › Appearance › Bo góc** chọn Vuông, Mềm, Tròn (mặc định) hoặc Rất tròn cho mọi nút, ô nhập, thẻ và bảng. Trong file config: `corner_radius = 0` đến `200` (phần trăm so với mặc định).
- **Hoàn tác cài đặt:** sau khi đổi một cài đặt trong Settings, chân cửa sổ có nút **Hoàn tác** để trả file config về như trước lần đổi đó. Nếu file đã bị sửa thêm (bằng tay hoặc lần lưu khác) thì app không hoàn tác và báo lý do, để không mất thay đổi mới.
- **Cài đặt đã thay đổi:** **Settings › Configuration › Cài đặt đã thay đổi** liệt kê mọi key mà file `config-gpui.local.toml` đang đặt khác mặc định (ví dụ `colors.dark.accent = "#6cb6ff"`), mỗi dòng có nút **Reset** để đưa riêng key đó về mặc định.
- **Đổi theme theo giờ:** chọn chế độ **Hệ thống** (một theme cho bản sáng, một cho bản tối) rồi gõ khoảng giờ vào **Settings › Appearance › Đổi theo giờ**, ví dụ `07:00-19:00`. Trong khoảng đó app dùng bản sáng, ngoài khoảng đó dùng bản tối, thay cho chế độ sáng/tối của hệ điều hành; khoảng qua nửa đêm như `22:00-06:00` cũng được. Theme đổi trong vòng 30 giây sau mốc giờ. Để trống thì theo hệ điều hành như cũ. Trong file config: `[theme_schedule] light = "07:00"`, `dark = "19:00"`.
- **Màu tùy chỉnh:** **Settings › Appearance › Màu tùy chỉnh** cho chọn màu riêng cho từng thành phần, phủ lên bất kỳ theme nào: màu nhấn, nền, bảng, lớp nổi, sidebar, chữ, chữ phụ, lỗi, cảnh báo, con trỏ. Mỗi dòng hiện màu đang dùng (mã hex), các ô màu hợp với thành phần đó, một ô để gõ mã màu bất kỳ (`#3b82f6`, nhấn Enter để lưu, để trống để theo theme) và nút **Reset** để về màu của theme. Rê chuột qua một ô màu là mọi cửa sổ xem trước màu đó ngay, chưa lưu. Khi màu chọn làm chữ khó đọc (độ tương phản dưới mức WCAG: 4.5:1 cho chữ chính, 3:1 cho chữ phụ và màu đánh dấu), dòng đó báo **Khó đọc** kèm tỉ lệ tương phản và viền vàng quanh màu. Dòng **Áp dụng màu cho** chọn bộ màu đang sửa: **Mọi theme**, **Theme sáng** hoặc **Theme tối**. Màu riêng cho theme sáng/tối được ưu tiên hơn màu chung, nên chọn nền tối cho theme tối không làm theme sáng khó đọc. Trong file config: `[colors] accent = "#ec4899"`, `[colors.dark] background = "#0b1324"`, `[colors.light] ...`. Dòng **Lưu thành theme của tôi**: gõ tên rồi nhấn Enter để lưu theme đang dùng (kèm màu tùy chỉnh và độ tương phản) thành một theme mới trong `~/.config/herdr/gui-themes/`, hiện cùng danh sách Themes. Thư mục này chỉ OFA đọc, nên không ảnh hưởng Herdr hay Ghostty. Dòng **Chia sẻ bộ màu** có nút **Xuất…** để lưu bộ màu đang dùng ra một file `.toml` và **Nhập…** để nạp file người khác gửi (hoặc cả một `config-gpui.toml`): bảng `[colors]` trong file sẽ thay toàn bộ màu tùy chỉnh hiện tại.
- **Icon và màu trên giao diện:** mỗi lệnh trong thanh menu và Command Palette có icon viền xám cùng một bộ, mục đang chọn sáng lên thay vì tô màu. Cây thư mục IDE dùng hàng bo góc: file đang mở nằm trên nền xám đậm hơn, hàng đang rê chuột nhạt hơn. Màu đỏ/vàng dùng chung một token cho lỗi và cảnh báo trên mọi theme.
- **Tìm trong terminal** (`Cmd + F` / `Ctrl + Shift + F`): `Enter` / `Shift + Enter` nhảy tới kết quả cũ hơn / mới hơn. Thanh tìm nhớ truy vấn của từng pane; pane chưa tìm lần nào mở sẵn lần tìm gần nhất, và `Alt + ↑` / `Alt + ↓` duyệt 20 lần tìm gần đây.
- **Ctrl + cuộn chuột đổi cỡ chữ:** giữ `Ctrl` và lăn chuột lên để phóng to, xuống để thu nhỏ chữ trong terminal (như View › Increase/Decrease Font Size) và trong tab code. Trên trackpad, chữ đổi từng nấc khi vuốt đủ một dòng. Tắt trong **Settings › General › Ctrl + cuộn chuột để phóng to** (`[input] ctrl_scroll_zoom`). Bật **Cỡ chữ riêng từng tab** (`[input] zoom_per_tab`) để mỗi tab terminal nhớ cỡ chữ đã phóng, chuyển tab thì cỡ chữ đổi theo.
- **Xóa sạch ô nhập:** `Cmd + Shift + Backspace` (`Ctrl + Shift + Backspace` trên Linux/Windows) xóa toàn bộ nội dung ô đang gõ: khung chat của agent, ô tìm kiếm và ô trong các hộp thoại. Trong khung chat, `Cmd/Ctrl + Z` lấy lại nội dung vừa xóa. Ô terminal không đổi: dùng `Ctrl + U` như thường lệ.
- **Giữ màn hình sáng:** bấm icon cốc cà phê trên bottom bar để giữ màn hình luôn sáng và máy không ngủ khi để yên; cốc đầy là đang bật, bấm lần nữa để tắt. Tắt hẳn icon ở **Settings › Status bar › Giữ màn hình luôn sáng**, hoặc dùng `ofa caffeine`. Khi bật kèm thời gian (`ofa caffeine --for 2h`), bên cạnh cốc hiện thời gian còn lại (như `1h 20m`), cập nhật mỗi 30 giây.
- **Thanh bên phải mở panel trượt:** các nút Project, Notes, Orchestrator, Linear và Companies trên thanh bên phải không mở tab mới mà mở một panel trượt vào từ cạnh phải, cao hết cửa sổ, rộng theo nội dung (Notes 45%, Project 50%, Orchestrator/Linear 60%, Companies 70%, không bao giờ quá 70%). Phần còn lại của cửa sổ tối đi; bấm vào đó, nhấn `Esc` hoặc **Close** để đóng, **Full screen** để biến panel thành tab. Bấm nút khác trên thanh bên phải sẽ thay trang trong cùng panel. Review, Files (Go to File), Palette, Settings vẫn mở như cũ.
- **Kubernetes:** bật icon **Kubernetes** trong **Settings › General** (mặc định tắt, hoặc `[right_bar] kubernetes = true`) để có tab Kubernetes trong panel. Tab dùng `kubectl` và kubeconfig sẵn có của bạn: chọn context và namespace (chỉ áp dụng cho OFA, không đổi current-context của kubectl), xem pod với trạng thái (xanh: chạy, vàng: đang chờ/khởi động, đỏ: lỗi như `CrashLoopBackOff` hay `Init:CrashLoopBackOff`), số container sẵn sàng, số lần restart và tuổi. Danh sách tự đọc lại mỗi 10 giây khi tab đang mở. Nút **Logs**, **Shell**, **Describe** mở tab terminal chạy `kubectl logs -f`, `kubectl exec -it`, `kubectl describe pod`. OFA không lưu thông tin đăng nhập cluster nào; không có `kubectl` thì tab báo rõ. Chỉ chạy trên máy này (host từ xa bị từ chối).
- **Argo CD:** bật icon **Argo CD** trong **Settings › General** (mặc định tắt, hoặc `[right_bar] argocd = true`). Tab đọc danh sách ứng dụng qua phiên đăng nhập `argocd` sẵn có của bạn (`argocd login`); OFA không lưu thông tin đăng nhập Argo CD. Mỗi ứng dụng hiện trạng thái sync và health bằng màu. **Details** và **Diff** mở tab terminal chạy `argocd app get` và `argocd app diff`. **Sync** cần bấm hai lần: lần đầu đổi thành "Xác nhận sync", lần hai mới mở tab terminal chạy `argocd app sync` để bạn xem kết quả. Danh sách tự đọc lại mỗi 30 giây khi tab đang mở. Danh sách quá lớn (trên 16 MB) bị từ chối. Chỉ chạy trên máy này.
- **Grafana:** bật icon **Grafana** trong **Settings › General** (mặc định tắt, hoặc `[right_bar] grafana = true`). Đặt máy chủ trong file cấu hình: `[grafana] url = "https://grafana.example.com"` (chỉ được dùng http cho localhost; không có tên người dùng hay mật khẩu trong URL). Tạo service-account token trong Grafana rồi dán vào **Settings › Integrations** (lưu trong keyring), hoặc đặt biến môi trường `GRAFANA_TOKEN`. Tab hiện các cảnh báo đang kích hoạt, tự đọc lại mỗi 60 giây khi tab đang mở; ô tìm dashboard tìm theo tên, và bấm một dashboard để mở trang đó trong tab trình duyệt. Token chỉ được gửi tới đúng máy chủ đã cấu hình; chuyển hướng (redirect) bị từ chối để token không đi tới nơi khác.
- **Security:** bật icon **Security** trong **Settings › General** (mặc định tắt, hoặc `[right_bar] security = true`). Tab đọc các cảnh báo Dependabot đang mở của các kho github.com trong nguồn của orchestrator, bằng tài khoản GitHub đã đăng nhập, nặng nhất trước; nút mức độ lọc danh sách. Tab tự đọc lại mỗi 15 phút khi đang mở; nếu GitHub báo hết hạn mức thì chờ đến khi được phép. Token không có quyền hiện dòng "Token này không xem được cảnh báo". **Sửa bằng agent** mở hộp thoại fan-out của workspace với câu lệnh soạn sẵn; không có gì chạy cho đến khi bạn xác nhận. `ofa security` in lần đọc gần nhất.

### 2.3. Bộ Chuyển Nhanh Chế Độ Xem (1-Click Quick View)
Nút chuyển nhanh dạng 3 biểu tượng nằm ngay cạnh thanh tìm kiếm ở Sidebar bên trái:
- 📋 **Comfortable (List)**: Danh sách chuẩn đầy đủ, hiển thị chi tiết tên repo, nhánh git và chỉ báo trạng thái.
- 🗂️ **Orca (Cards)**: Dạng thẻ card bo góc nổi bật, hiển thị metadata host, PR liên quan và avatar người dùng.
- 📑 **Compact-rounded (Minimalist)**: Thu nhỏ tối đa chiều cao từng hàng, phù hợp với màn hình laptop nhỏ hoặc khi quản lý hàng chục dự án cùng lúc.

---

## 3. 💻 Quản Trị Terminal, Worktree & Không Gian Làm Việc

### 3.1. Chia Màn Hình Linh Hoạt (Split Panes) & Mẫu Layout
- **Làm mờ pane không focus:** bật **Settings › Tabs › Làm mờ pane không focus** (`[panes] dim_unfocused = true`). Khi tab được chia nhiều pane, mọi pane trừ pane đang gõ sẽ mờ đi để dễ thấy mình đang ở đâu. Bật thêm **Viền pane đang focus** (`[panes] focus_ring = true`) để pane đang gõ có viền màu nhấn. Muốn phóng một pane ra cả cửa sổ thì dùng **View › Toggle Pane Zoom**; bấm lại để trả về bố cục cũ.
- **Chia đôi linh hoạt**: Dùng phím tắt hoặc chuột kéo thả tab để chia đôi màn hình sang phải (`Ctrl+Shift+D`) hoặc xuống dưới (`Ctrl+Shift+E`).
- **Mẫu bố cục sẵn có (Layout Presets)**:
  - *Full Terminal*: 1 màn hình dòng lệnh duy nhất.
  - *Side-by-Side*: Chia đôi 1 bên viết code, 1 bên theo dõi log/agent.
  - *Trio Grid*: 1 màn hình lớn bên trái và 2 màn hình phụ xếp chồng bên phải.

### 3.2. Quản Lý Git Worktree & Branch Song Song
- Tạo và chuyển đổi giữa các git worktree chỉ bằng 1 cú click.
- Mỗi worktree hoạt động độc lập trên thư mục riêng, cho phép bạn làm việc trên nhiều nhánh (`feature`, `bugfix`, `hotfix`) cùng lúc mà không phải stash hay checkout đè lên nhau.
- Worktree mới là bản checkout sạch nên thiếu các file bị Git bỏ qua (`.env`, `CLAUDE.local.md`, `.herdr/worktree.toml` riêng). Liệt kê chúng trong `.worktreeinclude` ở gốc checkout chính (cú pháp `.gitignore`); trước khi đọc script setup, OFA chép các file khớp danh sách mà Git đang bỏ qua sang worktree, không ghi đè file đã có. Chưa hỗ trợ WSL và daemon cục bộ trên Windows.
- Ở form **New worktree**, dòng **Start from** chọn điểm bắt đầu của nhánh mới: mặc định là `HEAD` (kèm tên nhánh của checkout), bấm vào để tìm và chọn một nhánh cục bộ khác, mỗi dòng có 7 ký tự đầu của commit. Nhánh đã chọn được gửi đi bằng mã commit đầy đủ đang hiển thị, nên nhánh có bị dời hay xoá trước khi Git chạy thì worktree vẫn bắt đầu đúng commit đó. Không fetch gì; danh sách chỉ đọc được với daemon cục bộ của chính máy này.
- Bấm **Create** với một tên nhánh gõ tay thì form đóng ngay, focus vẫn ở chỗ cũ; dưới workspace vừa hỏi, sidebar hiện một dòng `worktree/brave-river-1a2b  12 giây  Đang checkout tệp` trong lúc Git checkout. Khi Herdr trả lời, script setup chạy nếu máy đó đang được hiển thị (tab setup chỉ lấy focus khi bạn chưa rời đi), và cửa sổ chỉ chuyển sang worktree mới nếu bạn vẫn ở đúng tab và pane lúc bấm. Nếu Herdr từ chối hoặc mất kết nối, dòng đó giữ lý do kèm **Retry** (gửi lại đúng yêu cầu cũ, kể cả commit đã chọn ở **Start from**) và **Dismiss**. Mỗi máy chỉ tạo một worktree nền cùng lúc. Chọn một PR, issue hay nhánh có sẵn trong danh sách của form thì vẫn chờ trong form như trước.

### 3.3. Điểm Khôi Phục Phiên (Checkpoints & Snapshots)
- Lưu lại trạng thái của toàn bộ cửa sổ, tab và đường dẫn làm việc thành các Checkpoint.
- Khi cần phục hồi ngữ cảnh dự án cũ, chỉ cần chọn Checkpoint tương ứng để tái hiện toàn bộ không gian làm việc.
- Số checkpoint giữ lại cho mỗi checkout (mặc định 50, từ 1 đến 500) chỉnh ở **Cài đặt > Chung > Số checkpoint tối đa** hoặc khoá `checkpoint_limit`; bản cũ nhất bị xoá khi có bản mới.

### 3.4. Tab Trình Duyệt Web Tích Hợp (In-App Browser Tabs)
- Mở trang web hoặc giao diện preview ứng dụng web ngay cạnh terminal:
  ```bash
  ofa browser open http://localhost:3000
  ```
- Tiết kiệm thao tác chuyển đổi qua lại giữa trình duyệt Chrome và Terminal.

### 3.5. Chế Độ IDE & Sửa Code Ngay Trong App
- **View › Bật/tắt chế độ IDE** (`Cmd + Shift + E` trên macOS, `Ctrl + Shift + E` trên Linux/Windows) biến cửa sổ thành một trình soạn thảo: cây thư mục của checkout đang focus nằm ở chỗ sidebar, tab code ở trên, terminal và agent ở dưới. Bấm lần nữa (hoặc nút ✕ trên cây) để quay lại giao diện cũ; các tab vẫn giữ nguyên.
- **Explorer (không cần chế độ IDE):** **View › Bật/tắt Explorer** (hoặc tìm "Toggle Explorer" trong Command Palette, gán phím qua `toggle_explorer`) hiện cùng cây thư mục ở chỗ sidebar mà giữ nguyên các nhóm terminal. Chuột phải vào file/thư mục: tạo file/thư mục, đổi tên, **Chuyển vào thùng rác** (không hỏi lại; khôi phục từ thùng rác của hệ điều hành), **Xóa vĩnh viễn** (hỏi xác nhận), tìm trong thư mục, lịch sử Git, blame, **Sao chép đường dẫn**, **Sao chép đường dẫn tương đối**, **Mở trong trình quản lý file**. Cây đọc danh sách file từ Git, nên thư mục không phải checkout Git sẽ báo lý do.
- **Vị trí terminal:** terminal của chế độ IDE có thể nằm dưới, trên, bên trái hoặc bên phải phần code. Chọn ở **Settings › General › Terminal trong IDE**, đặt `[code] terminal = "bottom" | "top" | "left" | "right"`, hoặc bấm nút chia đôi trên đầu cây thư mục để chuyển sang vị trí tiếp theo. Kéo đường chia để đổi kích thước.
- Cây thư mục lấy danh sách file từ Git (cả file mới chưa commit, tối đa 200.000 file), đánh dấu file đã sửa, và tự cập nhật vài giây một lần khi agent thêm file. Thư mục có icon màu xanh dương, mỗi loại file có màu riêng (Rust, TypeScript, Python, file cấu hình, Markdown…); tắt bằng `colorful_icons = false`.
- Chuột phải vào một dòng trong cây để **Tạo file**, **Tạo thư mục**, **Đổi tên** hoặc **Xoá** (xoá luôn hỏi lại trước). Nút `+` và nút thư mục ở đầu cây tạo file/thư mục ở gốc project; tên có thể chứa `/` để tạo luôn thư mục con.
- **Language server (LSP)**: nếu máy đã cài server cho ngôn ngữ (`rust-analyzer`, `gopls`, `typescript-language-server`, `pyright-langserver`/`pylsp`, `clangd`, `zls`, `lua-language-server`, PHP/Symfony: `intelephense` hoặc `phpactor`, Twig: `twiggy-language-server`, HTML/CSS/JSON: `vscode-langservers-extracted`, YAML: `yaml-language-server`), tab code tự dùng nó: lỗi được gạch chân khi gõ, `F12` đi tới định nghĩa, `Ctrl + Space` gợi ý code (cũng tự hiện sau `.` hoặc khi gõ được 2 chữ), `Shift + Alt + F` format file. Tắt trong **Settings › General › Code**.
- **Format khi lưu** và **Tự lưu** (lưu 1 giây sau khi ngừng gõ) bật trong **Settings › General › Code**, hoặc `[code] format_on_save = true` / `auto_save = true` trong config.
- **Tìm kiếm siêu tốc**: ở chế độ IDE, nhấn **Shift hai lần** để mở **Tìm mọi nơi** (giống PhpStorm) với các tab **All** (file + ký hiệu), **Symbols**, **Files**, **Text** (tìm chữ trong mọi file); `Tab` để chuyển tab. **Tìm trong các file**: `Cmd + Shift + F` (macOS) / `Ctrl + Alt + Shift + F` (Linux). Tab Text tìm song song trên mọi nhân CPU khi bạn gõ; bật **Aa** (Alt-C) để phân biệt hoa thường, **W** (Alt-W) nguyên từ, **.\*** (Alt-X) regex. Lần tìm đầu tiên tạo **index trigram** của project ở nền; các lần sau chỉ đọc những file có thể chứa từ khóa nên nhanh hơn nhiều, mà kết quả vẫn chính xác (file vừa sửa được đọc trực tiếp).
- **Thay thế trong các file**: bấm **Replace** (Alt-R) trong tab Text để hiện ô "Thay bằng"; mỗi dòng hiện trước kết quả (chữ cũ gạch ngang, chữ mới màu xanh). **Thay** (hoặc Alt-Enter) tạo checkpoint rồi thay dòng đang chọn; **Thay tất cả** hỏi lại, tạo checkpoint để có thể khôi phục, rồi thay mọi chỗ khớp. Ở chế độ regex có thể dùng `$1`, `${name}`. File đang mở có thay đổi chưa lưu sẽ được bỏ qua. Sau mỗi lần thay (thay tất cả hoặc thay từng dòng), nút **Hoàn tác** hiện trong tab Text (kể cả khi đóng rồi mở lại ô tìm kiếm): mỗi lần bấm hoàn tác một lần thay, mới nhất trước, tối đa 20 lần gần nhất; file nào bạn đã sửa tiếp sau đó được giữ nguyên để không mất công sức.
- Chuột phải vào thư mục trong cây: **Tìm trong thư mục…** chỉ tìm trong thư mục đó; **Loại khỏi tìm kiếm** để thư mục/file không được đánh index và tìm kiếm nữa (bấm lại **Đưa lại vào tìm kiếm**). Mỗi project có danh sách riêng, lưu trong OFA, không ghi vào repo. Thư mục Git đã ignore (như `vendor/`, `var/` của Symfony) vốn đã được bỏ qua.
- Bấm tên project ở đầu cây thư mục để chọn workspace (không gian) khác; cây thư mục tự chuyển sang checkout của workspace đó.
- File đã sửa có nút **Xem thay đổi** bên cạnh: bấm để mở tab Review đúng chỗ thay đổi của file đó. Diff dùng màu như GitHub: dòng thêm nền xanh lá, dòng xoá nền đỏ, chữ thay đổi và cột số dòng đậm hơn, tiêu đề mỗi đoạn (hunk) nền xanh dương.
- Nút **Chỉ hiện file đã thay đổi** (biểu tượng diff) ở đầu cây thư mục: cây chỉ còn các file Git báo là đã sửa, thêm, xoá, đổi tên hoặc chưa theo dõi, các thư mục mở sẵn; bấm lại để hiện tất cả file.
- **So sánh Git**: trong tab Review, ngoài **Uncommitted** và **Branch**, bấm **So sánh…** để chọn nhánh, nhánh từ xa hoặc tag (mới nhất trước) và xem thư mục làm việc khác gì so với nó (gồm cả phần chưa commit). Gõ để lọc; nếu không khớp gì, Enter dùng chữ đã gõ làm revision, ví dụ mã commit hay `HEAD~3`.
- **Soạn thảo**:
  - ngoặc và dấu nháy tự đóng (gõ lại ký tự đóng thì con trỏ nhảy qua; có vùng chọn thì bọc vùng chọn); cặp ngoặc tương ứng với ngoặc cạnh con trỏ được đóng khung. Tắt ở **Cài đặt › Chung › Code › Tự đóng ngoặc**.
  - **Nhiều con trỏ**: Alt+click thêm/bớt con trỏ; `Cmd/Ctrl + D` chọn từ dưới con trỏ rồi chọn thêm chỗ giống tiếp theo; `Cmd + Alt + ↑/↓` (macOS) hoặc `Ctrl + Alt + ↑/↓` thêm con trỏ ở dòng trên/dưới. Gõ, xoá, di chuyển, copy/cut/paste áp dụng cho mọi con trỏ; `Esc` về lại một con trỏ.
  - **Gập code**: bấm mũi tên ở lề cạnh số dòng, hoặc `Cmd + Alt + [` / `]` (macOS), `Ctrl + Shift + [` / `]` (Linux/Windows).
  - **Tự xuống dòng**: `Alt + Z` cho tab hiện tại, hoặc bật mặc định ở **Cài đặt › Chung › Code › Tự xuống dòng** (`[code] word_wrap`). Có đường gióng thụt lề cho từng cấp.
  - **Phóng to/thu nhỏ chữ** trong tab code: `Cmd/Ctrl + =`, `Cmd/Ctrl + -`, `Cmd/Ctrl + 0` để về cỡ gốc, hoặc giữ `Ctrl` và lăn chuột.
  - **Đầu tab code** hiện icon theo loại file, tên file (chấm vàng khi chưa lưu) và thư mục; số lỗi và trạng thái lưu là các nhãn nhỏ; các nút (Lưu, Preview, Blame, Outline, Mở trong editor) là icon, rê chuột để xem tên.
  - **Thanh trạng thái** dưới tab code: dòng/cột (bấm để mở **Đi tới dòng**), số ký tự đang chọn hoặc số con trỏ, mức phóng chữ, **Ngắt dòng** (bấm để bật/tắt), kiểu thụt lề, LF/CRLF, mã hoá, ngôn ngữ và chấm xanh khi có language server.
  - **Breadcrumb** dưới đầu tab code: tên file › lớp › hàm đang đặt con trỏ; bấm để nhảy tới.
- **Language server (thêm)**: rê chuột lên một từ để xem tài liệu và kiểu; `Shift + F12` liệt kê mọi nơi dùng (bấm để mở); `F2` đổi tên ký hiệu trên toàn project (file đang mở được sửa như gõ, hoàn tác được; file chưa mở được ghi thẳng); gõ `(` hoặc `,` hiện chữ ký hàm và tham số đang nhập (`Ctrl + Shift + Space` để gọi lại); `Cmd/Ctrl + .` hiện code action / quick fix.
- **Điều hướng**: `Cmd + [` / `Cmd + ]` (macOS) hoặc `Ctrl + Alt + ←/→` để quay lại/tiến tới vị trí trước khi nhảy (F12, nơi dùng, mở file từ Search Everywhere); `Cmd/Ctrl + E` mở **File gần đây** (tab **Recent** của Search Everywhere).
- **Thay đổi so với Git ở lề**: vạch xanh lá là dòng thêm, xanh dương là dòng sửa, tam giác đỏ là chỗ có dòng bị xoá, cập nhật ngay khi gõ. Bấm vào vạch để xem nội dung cũ và **Hoàn tác** đoạn đó.
- **Commit trong IDE**: bật **Chỉ hiện file đã thay đổi**, mỗi file có nút `+` để stage (`−` để bỏ stage); gõ nội dung vào ô commit rồi bấm **Commit** (hoặc `Cmd/Ctrl + Enter`): commit các file đã stage, hoặc tất cả nếu chưa stage file nào.
- **Xem trước**: mở file ảnh (png, jpg, gif, webp, svg…) để xem ảnh ngay trong tab; file Markdown có nút **Preview** để xem bản hiển thị bên cạnh nội dung.
- **Chạy task**: nút ▶ ở đầu cây thư mục liệt kê task của project (script trong package.json với npm/pnpm/yarn/bun, script composer, cargo build/test/run/clippy, Makefile, justfile, phpunit, `bin/console cache:clear`) và chạy trong một pane terminal mới. Ở chế độ IDE, bấm vào `file:dòng` trong output terminal sẽ mở file đó trong tab code.
- **Gỡ lỗi (debugger)**: bấm vào số dòng để đặt/bỏ breakpoint (chấm đỏ). `F5` bắt đầu gỡ lỗi file đang mở (hoặc tiếp tục chạy), `Shift + F5` dừng, `F10` bước qua, `F11` bước vào, `Shift + F11` bước ra. Khi dừng, dòng hiện tại được tô vàng; khung dưới tab code hiện call stack (bấm để xem biến của frame đó), biến cục bộ và output. Cấu hình lấy từ `.vscode/launch.json` nếu có (python/debugpy, go, lldb/codelldb/cppdbg); nếu không thì chạy thẳng file Python, package Go, hoặc binary Cargo trùng tên thư mục. Cần cài sẵn `debugpy`, `dlv` hoặc `lldb-dap`.
- **Blame inline (như GitLens)**: dòng đang đặt con trỏ hiện mờ, nghiêng ở cuối dòng: tác giả, cách đây bao lâu và tiêu đề commit (dòng chưa commit ghi "Chưa được commit"). Mặc định bật; tắt trong **Cài đặt › Chung › Code › Blame trên dòng** hoặc `[code] inline_blame = false`.
- **Rê chuột vào blame** (chú thích ở cột trái hoặc blame inline cuối dòng) khoảng nửa giây để hiện thẻ chi tiết commit: mã commit, tác giả và email, ngày giờ, cách đây bao lâu và toàn bộ nội dung message. Bấm vào blame inline hay chú thích để mở commit trong tab Review.
- **Blame trong cây thư mục**: rê chuột vào một file hoặc thư mục trong cây để xem commit gần nhất đã sửa nó (mã commit, tác giả, cách đây bao lâu, tiêu đề). Chuột phải vào file → **Blame** để mở file với blame từng dòng ở cột trái.
- **Blame từng dòng**: bấm **Blame** ở đầu tab code để hiện bên trái số dòng ngày commit và tác giả của từng đoạn dòng; dòng đang đặt con trỏ hiện đầy đủ mã commit, tác giả, thời gian và tiêu đề ở dưới editor. Bấm vào chú thích để mở commit đó trong tab Review, ngay tại file. Blame tự cập nhật khi file trên đĩa thay đổi; khi đang sửa mà chưa lưu thì blame tạm ẩn để không gán nhầm dòng. Bấm **Ẩn blame** để tắt.
- **Blame trong Review**: bấm nút **Blame từng dòng** (biểu tượng người) ở đầu tab Review để mỗi dòng của diff hiện tác giả và thời gian của commit đã đưa dòng đó vào: dòng xoá theo phiên bản cũ, dòng thêm và dòng không đổi theo phiên bản mới. Rê chuột để xem mã và tiêu đề commit; bấm vào để mở riêng commit đó, nhờ vậy có thể lần ngược lịch sử của một dòng qua từng commit.
- **Lịch sử Git**: bấm **Lịch sử…** trong tab Review để xem 300 commit gần nhất (mã, tiêu đề, tác giả, thời gian); chọn một commit để xem riêng thay đổi của commit đó so với commit cha. Chuột phải vào file hoặc thư mục trong cây → **Xem lịch sử Git** để chỉ liệt kê các commit đã đụng tới nó; chọn commit thì Review mở ngay tại file đó.
- Editor tô màu cú pháp cho rất nhiều ngôn ngữ (bộ cú pháp của `bat`), gồm cả TypeScript/TSX, TOML, Kotlin, Swift, Dockerfile.
- Tab code sửa được trực tiếp, chạy native trên cả Linux: gõ tiếng Việt qua Telex/VNI, `Cmd/Ctrl + S` để lưu, `Cmd/Ctrl + Z` để hoàn tác, `Tab`/`Shift + Tab` để thụt lề.
  - `Cmd/Ctrl + F`: tìm trong file (Enter/F3 tới kết quả sau, Shift + Enter/Shift + F3 về trước, Esc để đóng). `Ctrl + G`: đi tới dòng.
  - `Cmd/Ctrl + /`: comment/bỏ comment các dòng đang chọn. `Alt + ↑/↓`: di chuyển dòng. `Alt + Shift + ↑/↓`: nhân đôi dòng. `Cmd/Ctrl + Shift + K`: xoá dòng. Dấu chấm trên tab là còn thay đổi chưa lưu; đóng tab khi chưa lưu sẽ được hỏi một lần.
- Khi agent sửa file đang mở: nếu bạn chưa gõ gì, tab hiện bản mới ngay; nếu bạn có thay đổi chưa lưu, tab báo "Đã đổi trên đĩa" kèm nút Tải lại và Lưu.
- Thích editor trong terminal? `Cmd/Ctrl + click` vào đường dẫn file mà terminal in ra để mở nó trong `$EDITOR` (Neovim, Helix, Vim…) ở một pane chia đôi, đúng dòng. Đặt `editor_command` để chọn editor khác.

### 3.6. Giao Diện App & Khung Chat
- **Settings › General › Giao diện: Trò chuyện** (hoặc `interface = "app"` trong config) đổi cửa sổ sang giao diện dạng app: agent Claude Code hiện thành khung chat thay cho terminal, sidebar và thanh tab dùng font giao diện thay cho font mono, tab là các viên bo góc. Header cùng màu với status bar và được ngăn với phần thân bằng một đường kẻ mảnh; các nút trên status bar (Theme, Shortcuts, model, phiên Claude Code, phiên bản) sáng lên thành viên bo góc khi rê chuột. Chọn **Terminal** để quay lại giao diện cũ. Chuyển nhanh vòng qua ba giao diện bằng **View › Chuyển giao diện (Terminal / Trò chuyện / IDE)** hoặc `Cmd + Alt + I` (`Ctrl + Alt + I` trên Linux/Windows): cửa sổ đổi ngay, lựa chọn được lưu ở nền. Các công tắc trong Settings cũng đổi ngay khi bấm, không chờ ghi file xong.
- Tin nhắn của bạn ở bên phải, câu trả lời của agent hiện dạng Markdown, mỗi lệnh agent chạy (Bash, Read, Edit…) là một dòng gọn có dấu ✓ khi xong hoặc ✗ khi lỗi.
- Gõ vào ô dưới cùng rồi nhấn `Enter` để nhắn cho agent; `Shift + Enter` để xuống dòng. Ô nhập tự xuống dòng khi chữ dài và cao dần tới 8 dòng. Khi agent đang hỏi xác nhận (ví dụ xin quyền chạy lệnh), bấm **Trả lời trong terminal**; trả lời xong khung chat tự quay lại.
- Nút **Terminal** ở đầu khung chat hiện terminal của agent đó; nút **Chat** ở góc terminal đưa khung chat trở lại.
- **Giao diện có 3 lựa chọn** (Settings › General › Giao diện, hoặc `ofa config set interface …`): **Terminal** (mặc định, `terminal`), **Trò chuyện** (`app`: agent Claude Code tự mở thành khung chat) và **IDE** (`ide`: cũng giao diện dạng app nhưng agent giữ terminal, bấm nút **Chat** ở góc terminal để xem dạng chat). Lệnh **Chuyển giao diện** đổi vòng qua cả ba. Lưu ý: bản OFA cũ hơn không đọc được `interface = "ide"` và sẽ dùng setting mặc định cho toàn bộ giao diện.
- Chữ đã gõ trong khung chat mà chưa gửi được giữ riêng cho phiên Claude Code đó: đổi sang agent khác, quay lại, hay mở lại app thì chữ vẫn còn, và hàng agent trong sidebar có dấu bút chì. Gửi đi thì bản nháp mất; phiên mới do `/clear` mở bắt đầu trống. Bản nháp chỉ lưu trên máy này, trong `drafts.json` (tối đa 64 bản, mỗi bản 32 KiB).
- Hiện chỉ hỗ trợ Claude Code chạy trên máy này. Agent khác (Codex, Gemini…) và agent trên máy SSH vẫn hiện terminal.

### 3.7. Điểm Khôi Phục Trước Lệnh Kiểm Tra Rủi Ro
- Lệnh kiểm tra (check) của một gate chạy không có người trông. Nếu nó khớp mẫu nguy hiểm (`rm -rf`, `git reset --hard`, `git push --force`, `drop database`, `git clean -f`, hoặc mẫu bạn thêm vào `[undo] patterns` trong config.toml), OFA tạo một checkpoint của checkout trước khi chạy (xem và khôi phục trong hộp thoại Checkpoints hoặc `ofa checkpoint`), và không chạy nếu không tạo được. Checkpoint chạy script POSIX shell nên trên Windows lệnh nguy hiểm bị từ chối.
- Khi check thất bại, kết quả ghi tên ref và lệnh `git restore` để quay lại. Điểm khôi phục không gồm file mới chưa theo dõi.
- Không áp dụng cho lệnh bạn tự gõ trong terminal: OFA không thấy nội dung dòng lệnh đó.

---

## 4. 🤖 Trợ Lý AI, Bàn Điều Phối & Đội Ngũ Agent (Orchestrator)

### 4.1. Bàn Điều Phối (Orchestrator) & Bảng Kanban
- Đồng bộ hóa các Issue và Pull Request từ **GitHub** và **Linear**.
- Bảng Kanban tự động chia thành 6 làn trực quan:
  - 📥 **Backlog**: Các công việc đang chờ.
  - 📋 **Ready**: Công việc đã sẵn sàng phân bổ cho Agent.
  - ⚙️ **Building**: Agent đang tích cực viết code trong terminal.
  - ⚠️ **Attention**: Công việc gặp lỗi hoặc cần người dùng can thiệp nhập dữ liệu.
  - 🔍 **Review**: Đã xong việc, chờ bạn duyệt code và chạy test.
  - ✅ **Done**: Công việc đã hoàn tất và được merge vào nhánh chính.

### 4.2. Mô Hình "Công Ty" Đa Agent (Multi-Agent Organization)
- **Tạo công ty:** mở **Cài đặt › Công ty** → **+ Tạo công ty**, chọn một đội có sẵn (thẻ mẫu), "Mô tả để AI tạo" hoặc "Trống", nhập tên (hoặc mô tả) rồi bấm **Tạo**. Công ty mới được chọn ngay.
- **Ai đang làm, ai đang rảnh:** tab **Tổng quan** mở đầu bằng sơ đồ hoạt động: sơ đồ tổ chức, mỗi người là một thẻ có chấm màu và nhãn trạng thái (Cần bạn, Đang làm việc, Cần sửa, Chờ duyệt, Chờ merge, Đang mở, Rảnh), nhánh đang làm và số lượt chạy; dòng đầu ghi "N / M người đang bận" và đếm từng trạng thái. Trạng thái đổi ngay khi agent đổi, và đọc lại ledger mỗi 30 giây.
  - Mỗi thẻ ghi lượt chạy bắt đầu bao lâu rồi, chi tiêu hôm nay và số việc đã merge tuần này.
  - Run đã merge chỉ được giữ tới hết kỳ ngân sách đang chạy (ngày, tuần hoặc tháng): ngân sách và hạn mức chi tiêu vẫn tính đủ, nhưng sau đó OFA xoá timeline, chi phí theo run và số đã merge của nó.
  - **Bấm vào thẻ** để mở workspace thành viên đang làm (hoặc orchestrator nếu chưa có workspace nào hiện nhánh đó).
  - Thành viên Rảnh của công ty đang dùng có nút **Giao việc**: chọn một mục trong orchestrator, hộp thoại giao việc mở sẵn cấu hình của người đó; bạn xác nhận để giao.
  - Khi ai đó **Cần bạn**, nút công ty trên sidebar hiện chấm đỏ có số người đang chờ và app gửi thông báo desktop (trừ khi đã tắt thông báo); bấm thông báo để tới workspace đó.
- **Tiến độ công việc:** tab **Tiến độ** là bảng workflow: mỗi cột một giai đoạn có màu riêng (Đang làm việc, Cần bạn, Đang mở, Cần sửa, Chờ duyệt, Chờ merge, Xong tuần này), mỗi việc là một thẻ có avatar người làm, nhánh, thời gian và thanh tiến độ 5 bước. Bấm thẻ để xem việc đó đã tới bước nào, timeline từng bước và nút **Mở workspace**. Người đang rảnh hiện ở đầu bảng kèm nút **Giao việc**.
- **Báo cáo so sánh:** dưới sơ đồ hoạt động, tab **Tổng quan** có ba biểu đồ thanh cùng một màu, mỗi thanh ghi kèm số: **Luồng công việc** (số việc ở từng giai đoạn, từ Đang làm việc tới Xong tuần này), **Chi phí hôm nay theo thành viên** và **Đã merge tuần này theo thành viên**. Thanh dài nhất là người cao nhất, nên so sánh được ngay bằng mắt.
- **Xem nhanh:** tab **Tổng quan** của công ty có các thẻ Autopilot (chế độ, số đề xuất chờ duyệt, Mở hàng chờ, Dừng khẩn cấp), Chi tiêu so với ngân sách, Hôm nay, Đội ngũ và Kho mã, nên không cần gõ `ofa autopilot status`, `ofa budget` hay `ofa digest`.
- **Sửa công ty:** bấm vào công ty trong danh sách. Tab **Cơ bản** (tên, mục tiêu, GitHub, kho mã) và **Đội ngũ** (vai trò, thành viên, sơ đồ) luôn hiện; bật **Hiện cài đặt nâng cao** để thấy tab **Tự động** (autopilot, model phụ, routine, handoff) và **Quy tắc** (duyệt trước khi merge, ngân sách, cổng chất lượng, quyền). Mọi mục đều sửa được trong app; **Mở TOML** chỉ còn là đường dự phòng.
- Thiết lập cơ cấu tổ chức đội ngũ Agent trong tệp cấu hình `companies/<slug>.toml`:
  - **Phân vai (Roles)**: Tech Lead, Backend Dev, Frontend Dev, QA Engineer, Security Auditor.
  - **Trần ngân sách (`spend_cap_usd`)**: Giới hạn chi phí tối đa cho từng Agent hoặc toàn bộ phiên làm việc.
  - **Chuyển giao việc (`[[handoffs]]`)**: Tự động chuyển giao task cho Agent cấp trên hoặc Agent chuyên trách khi gặp sự cố.
  - **Tác vụ định kỳ (Routines)**: Lên lịch cron tự động chạy các task bảo trì, quét bảo mật, hoặc cập nhật dependency.

### 4.3. Chế Độ Tự Chạy Autopilot & Cổng Kiểm Soát (Quality Gates)
- **3 cấp độ quyền hạn**:
  - `auto`: Tự động thực thi không cần hỏi.
  - `confirm`: Mở hộp thoại yêu cầu người dùng bấm duyệt trước khi thực hiện (áp dụng cho các hành động push branch, mở PR, merge code).
  - `deny`: Tuyệt đối không cho phép Agent thực hiện.
- **Cổng chất lượng bắt buộc (Gates)**: Cổng `checks` (linter/format), cổng `e2e` (test đầu-cuối), và cổng `code_review` chặn không cho phép hoàn tất việc nếu chưa đạt tiêu chuẩn.

### 4.4. Thư Viện 313 Skill & Bộ Bài Học (Lessons)
- Tích hợp sẵn **313 skill chuyên sâu** chia thành 18 danh mục (Lập trình, Marketing, SEO, Thiết kế, Pháp lý,...).
- Bật/tắt nhanh bằng lệnh CLI:
  ```bash
  ofa skills enable --category marketing
  ```
- **Bài học dự án (`ofa lessons`)**: Lưu trữ các quy tắc và kinh nghiệm đã học giữa các phiên làm việc để Agent không lặp lại sai lầm cũ.
- **Dàn ý tài liệu (`ofa docs`)**: Trích xuất dàn ý Markdown của repository để Agent nắm cấu trúc dự án mà không tốn token đọc toàn bộ mã nguồn.

### 4.5. Ra Lệnh Bằng Giọng Nói (Voice Input)
- Chỉ có trong PWA trên điện thoại: nhấn nút Microphone để đọc câu lệnh bằng tiếng Việt hoặc tiếng Anh.
- Giọng nói được chuyển thành văn bản và truyền vào prompt của Agent. App desktop không có nhập giọng nói.

### 4.6. Tab Tasks (Agent Giám Sát)
- Mỗi workspace có một tab **Tasks** để theo dõi cây task của agent giám sát; mở bằng `ofa task open`.
- Chạy lại, nhắn agent, tạm dừng, sửa hạn mức và dọn worktree (trên máy tính và điện thoại): xem [Điều phối đa agent](multi-agent.md#thao-tác-của-người-dùng).

---

## 5. 📱 Điều Khiển Từ Xa Di Động (Remote PWA) & Dịch Chuyển (Teleport)

### 5.1. Ghép Đôi Điện Thoại Qua PWA
6. Chạy lệnh mở cổng ghép đôi trên máy tính:
   ```bash
   ofa remote open
   ```
7. Ứng dụng sẽ hiển thị mã QR cùng dãy 6 chữ số xác thực.
8. Dùng camera điện thoại quét mã QR (hỗ trợ cả mạng LAN nội bộ và mạng an toàn Tailscale).
9. Nhập 6 chữ số và chọn **"Thêm vào Màn hình chính" (Add to Home Screen)** để sử dụng như app native độc lập.

### 5.2. Các Tính Năng Đột Phá Trên Mobile Remote
- ⌨️ **Mobile Dev Quick Bar**: Dải phím nổi tiện lợi phía trên bàn phím ảo gồm các phím lập trình thiết yếu (`ESC`, `Ctrl+C`, `Tab`, `|`, `~`, `/`, `-`, `↑`, `↓`) cùng các macro 1 chạm (`git status`, `cargo test`, `pnpm dev`, `clear`). Có phản hồi xúc giác rung nhẹ (Haptics) mỗi khi chạm phím.
- 🔔 **Cảnh Báo Chuông Terminal & Thông Báo Đẩy**: Khi terminal kích hoạt mã chuông Bell (`\x07`) hoặc khi Agent chạy xong bài test, điện thoại sẽ tự động phát rung và gửi Web Notification.
- 🔒 **Khóa Ứng Dụng Sinh Trắc Học & Mã PIN (App Lock)**: Khóa màn hình terminal bằng Touch ID, Face ID (WebAuthn) hoặc mã PIN 4 chữ số bí mật để bảo vệ mã nguồn khi bạn rời khỏi điện thoại.
- 🎙️ **Micro Nhập Lệnh Giọng Nói**: Đọc câu lệnh trực tiếp từ điện thoại vào terminal máy tính.
- 🧩 **Lệnh claude-swap, /mods, /tutien**: menu bên trái của app Android có nhóm Profile, Mods và Tu tiên để gõ lệnh plugin vào agent Claude đang focus, có xác nhận đỏ cho lệnh nguy hiểm (xem 6.9).
- 📐 **Terminal vừa khít màn hình điện thoại**: tab Terminal gắn vào pane đang focus với số cột và dòng vừa màn hình điện thoại, chữ cỡ cố định, giống app SSH. Trong lúc điện thoại xem, Herdr thu pane đó trên máy tính về đúng kích thước này, nên chữ tự xuống dòng theo điện thoại. Khi điện thoại rời tab Terminal, khóa màn hình hoặc đóng trang khoảng 10 giây, pane trở lại kích thước trên máy tính. Xoay ngang thì lưới đổi theo. Đổi pane focus trên máy tính thì điện thoại theo pane mới. Mỗi lúc chỉ một điện thoại xem được kiểu này; hai điện thoại cùng mở sẽ tranh nhau. Cửa sổ OFA nối tới máy khác qua SSH hoặc WSL vẫn dùng cách cũ: vẽ lưới của máy tính và co chữ cho vừa (nút icon **Gọn**).
- 🎨 **Giao diện SaaS trên điện thoại**: menu, hộp thoại, bảng trượt và trang Cài đặt dùng chung một kiểu (nền nổi, viền mảnh, bo 16px). Nút **Hành động** trên header app Android và nút **Gọn**, Sáng/Tối/Tự động trên PWA chỉ còn icon; giữ ngón tay hoặc rê chuột lên để xem tên. Trình duyệt và Thay đổi nằm trong menu ⋮. Trên tab Terminal của app Android, mỗi chip agent ghi tên tab trước tên agent (cần OFA desktop cùng bản); model, effort, advisor và context gom vào một icon, bấm vào mới hiện chi tiết và lệnh đổi model/advisor.

### 5.3. Dò Tìm Thiết Bị (Device Discovery) & Dịch Chuyển (Teleport)
- Tự động dò tìm các thiết bị chạy Herdr daemon trong cùng mạng LAN qua mDNS hoặc các máy chủ SSH đã lưu.
- **Teleport (Dịch chuyển Không Gian)**: Chuyển toàn bộ phiên làm việc, tab và tiến trình terminal từ máy này sang máy khác trên mạng một cách mượt mà.

---

## 6. 📊 Tiện Ích Lập Trình Viên, Siêu Tính Năng & Giao Diện Đột Phá

### 6.1. Giám Sát Tải Hệ Thống (System Load)
- Theo dõi theo thời gian thực mức tiêu thụ CPU, RAM, GPU và tốc độ đọc/ghi I/O của toàn bộ các tiến trình terminal và agent.
- Cảnh báo trực quan khi tiến trình chiếm dụng quá nhiều bộ nhớ hoặc vượt ngưỡng ngân sách chi tiêu của công ty.

- **Tiến trình của app**: bấm icon nhịp tim ở đầu trái bottom bar, **View › Tiến trình của app** hoặc Command Palette → "App Processes". Một bảng trượt ra từ cạnh trái (cao hết cửa sổ, rộng tối đa 70%) liệt kê chính OFA và mọi tiến trình nó khởi chạy (language server, trình gỡ lỗi, công cụ đang chạy) dạng cây, kiểu System Monitor: cột Tên, PID, CPU, RAM cập nhật vài giây một lần; bấm tiêu đề cột để sắp xếp (bấm lần nữa để đảo chiều, lần thứ ba về thứ tự cây); bấm mũi tên cạnh tiến trình cha để thu gọn/mở rộng. Gõ phím bất kỳ để lọc theo tên, lệnh hoặc PID (tiến trình cha của kết quả vẫn hiện để giữ cây); `Backspace` xóa bớt, `Esc` xóa bộ lọc trước rồi mới đóng bảng. Mỗi dòng có biểu đồ cột nhỏ của CPU trong khoảng một phút gần nhất. Cách sắp xếp và các nhánh đã thu gọn được nhớ cho lần mở sau. Tổng CPU và RAM ở đầu bảng; tiến trình dùng nhiều CPU hiện màu vàng; tiến trình giữ trên 90% CPU suốt 30 giây có nhãn đỏ **bận 30s+** và đầu bảng đếm số tiến trình như vậy. Icon ✕ ở mỗi dòng hỏi lại trước khi gửi SIGTERM cho đúng tiến trình đó; với tiến trình cha, hộp xác nhận có thêm nút **Kết thúc kèm N tiến trình con** để dừng cả nhánh, từ lá lên gốc; dòng của chính app không có nút. Tiến trình trong terminal thuộc Herdr: xem trong menu chuột phải của pane → **Tiến trình**. Thứ tự các nút bên phải bottom bar (giữ màn hình sáng, Theme, Phím tắt, Báo lỗi) đổi được bằng mũi tên lên/xuống ở **Settings › Status bar › Thứ tự** (`[status_bar] order = ["theme", "keep_awake"]`; nút không liệt kê giữ chỗ mặc định). Icon nhịp tim có thể hiện kèm tên, chỉ icon hoặc ẩn đi ở **Settings › Status bar › Tiến trình của app** (`[status_bar] processes`).

### 6.2. Cửa Sổ Nhật Ký Chẩn Đoán (Diagnostics & Log Window)
- Mở nhanh bằng phím tắt `Ctrl + Shift + L` (hoặc từ menu Hamburger).
- Xem toàn bộ log giao tiếp giữa OFA client và Herdr daemon, lọc theo cấp độ `INFO`, `WARN`, `ERROR` phục vụ việc debug lỗi kết nối.

### 6.3. Cổng Mạng Đang Lắng Nghe
- Bật `show_listening_ports` để thanh trạng thái liệt kê các cổng đang mở trên máy. Danh sách chỉ hiển thị cổng, không phân loại dịch vụ hay kiểm tra sức khỏe.

### 6.4. Âm Thanh Thông Báo
- OFA phát âm thanh khi một agent xong việc hoặc cần bạn chú ý. Chỉnh âm lượng trong Cài đặt; đặt biến môi trường `OFA_DISABLE_SOUND` để tắt hẳn.

### 6.5. Công Cụ Nâng Cao
- **Sandbox cho lệnh kiểm tra gate**: Đặt `[sandbox] image = "rust:1"` trong config.toml để lệnh kiểm tra của gate chạy trong container Docker dùng một lần, với checkout gắn vào `/workspace`. Tùy chọn `memory_mb` và `cpus` giới hạn tài nguyên. Container cô lập môi trường và công cụ của máy, nhưng checkout vẫn đọc-ghi.
- **Nén output cho Explain**: Lệnh "Explain Terminal Output" bỏ thanh tiến trình và spinner, giữ dòng lỗi và dòng ngay sau đó, rồi mới gửi cho trợ lý. Mức tiết kiệm phụ thuộc vào output.
- **AI cho code, Explorer và SQL**: nút **Giải thích bằng AI** trên đầu mỗi tab code gửi phần đang chọn (hoặc cả file nếu không chọn gì) cho trợ lý; trong Explorer, chuột phải vào file › **Giải thích bằng AI**. Trợ lý nói code làm gì, lỗi/rủi ro có thể có và một cải tiến cụ thể; với file `.sql` nó nói thêm query trả về/thay đổi gì và cảnh báo UPDATE/DELETE thiếu WHERE, quét toàn bảng, thiếu index. Cùng điều kiện như Explain: công ty phải bật `[assistant] enabled = true`, lần đầu trong cửa sổ phải bấm **Gửi**, bí mật được che trước khi gửi, câu trả lời chỉ hiển thị hoặc sao chép, không bao giờ tự chạy.

### 6.6. Giao Diện Tương Tác
- **Chế độ năng lượng**: Settings › General › Power profile gồm Tiết kiệm điện, Cân bằng, Hiệu năng. Tiết kiệm điện tắt cuộn mượt và đo nền thưa hơn bốn lần. Không giới hạn cứng CPU hay RAM.

### 6.7. Dọn Dẹp Ổ Đĩa (Clean up)
- Bấm icon thùng rác **Clean up** trên thanh truy cập nhanh bên phải (bật thanh này bằng `[right_bar] show = true`; giấu icon bằng `cleanup = false`). Một ngăn trượt ra từ cạnh phải và **quét máy này** để tìm thứ có thể giải phóng. Bấm icon lần nữa, bấm nền mờ hoặc đóng cửa sổ thì đóng ngăn và **dừng** lượt quét hoặc lượt xóa đang chạy. Clean up chỉ làm việc với phiên Herdr local của máy này, hoặc với một thiết bị SSH (xem dưới); ở phiên khác (WSL, socket) ngăn báo cần chuyển về phiên local và không quét gì.
- **Quét** chỉ đọc (trừ file mẫu hoạt động Docker nói ở dưới), chạy ở luồng riêng nên giao diện không bị khựng, hiện tên giai đoạn (worktree, build cache, Docker) cùng tiến độ `n/tổng`. Kết quả chia ba nhóm, mỗi nhóm có tổng dung lượng có thể giải phóng; dấu `≥` nghĩa là con số chỉ là cận dưới (kích thước chưa đo hết, quét chưa đủ, hoặc worktree chưa tra cứu được pull request):
  - **Worktrees**: workspace Herdr trên worktree đã merge và sạch thì có thể xóa; cái còn lại bị **giữ** kèm lý do (có file chưa commit hoặc chưa theo dõi, có file ignored chỉ checkout này có, có commit sau lúc merge, agent đang làm việc trong đó, chạy archive script khi xóa, hoặc không kiểm tra được). Worktree Git biết mà không workspace nào dùng chỉ được **liệt kê**, kèm các mục metadata cũ mà `git worktree prune` sẽ bỏ.
  - **Build caches**: `target/`, `node_modules/`, `.gradle/`, `build/` và `__pycache__/` trong các checkout Herdr biết, chỉ khi file đánh dấu loại đó còn nguyên.
  - **Docker**: image không gắn tag và không ai dùng, container đã dừng, volume không dùng, build cache. Chỉ với Docker chạy trên máy này; Docker ở máy khác hoặc chưa cài/chưa chạy thì chỉ có ghi chú.
  - **Container đang chạy mà có vẻ không còn dùng** (chỉ trên Linux) đứng đầu nhóm Docker, mỗi dòng là một compose project hoặc một container lẻ. OFA chỉ **dừng** chúng (`docker container stop`), không bao giờ xóa container hay volume; lần quét sau chúng hiện lại như container đã dừng. Lý do: thư mục compose project trong home đã mất, task OFA chứa nó đã kết thúc, im lặng CPU và mạng suốt `docker_idle_hours` giờ máy thức, hoặc đã chạy ít nhất `docker_max_uptime_days` ngày. Chỉnh trong `config.toml`: `[cleanup] docker_idle_hours = 24`, `docker_max_uptime_days = 14` (cả hai ít nhất 1), `docker_keep = []` (tên container hoặc compose project không bao giờ đề xuất, ví dụ `["portainer"]`). Gắn nhãn `ofa.keep=true` để giữ một container. Container chạy với `--rm`, testcontainers và swarm task không bao giờ được đề xuất; lý do im lặng và chạy lâu bỏ qua container mở stdin và restart policy `always` hoặc `unless-stopped`. Lưu ý: container có restart policy `always` đã dừng sẽ **chạy lại** khi daemon Docker khởi động lại (ví dụ sau khi reboot). Để đo im lặng, lượt quét ghi đúng một file, `cleanup-docker-activity.json` trong thư mục state của OFA. Chỉ xác nhận được trên máy tính: điện thoại thấy các dòng này nhưng không tick được, và AI pick không bao giờ chọn chúng.
- **Tick chọn**: mặc định đã tick thứ dựng lại được hoặc đã merge (workspace worktree, build cache, image, build cache Docker; cache trong thư mục có pane đang mở thì không). Container, volume và dọn metadata Git **không** tick sẵn vì có thể chứa dữ liệu; riêng container đang chạy có thư mục compose project đã mất thì tick sẵn, trừ khi thư mục đó nằm trong một checkout Git hoặc có pane đang mở ở đó. Bấm một dòng để tick/bỏ tick, ô vuông ở tiêu đề nhóm tick cả nhóm; dòng có dấu hiệu pane đang ở trong đó. Đang xóa thì các ô tick bị khóa.
- **Xóa**: nút **Delete** (kèm dung lượng sẽ giải phóng) mở hộp xác nhận nêu số mục mỗi nhóm; tick volume thì có thêm cảnh báo đỏ. Chỉ khi bạn xác nhận mới xóa gì đó, và chỉ những mục đã tick.
- **Kiểm tra lại từng mục**: trước khi xóa mỗi mục, OFA kiểm tra lại nó còn đúng như lúc quét, nếu không thì **bỏ qua** và ghi lý do (Herdr đã khởi động lại, Docker nay nói chuyện với daemon khác, thư mục nay là symlink hoặc đã chuyển chỗ, file đánh dấu loại cache đã mất, Git nay theo dõi nó, container chạy lại, volume được dùng lại, workspace đã đổi). Worktree của workspace đi qua daemon Herdr từng cái một: OFA kiểm tra lại pull request và trạng thái sạch rồi mới xin daemon xóa, và chỉ tính là đã giải phóng khi daemon trả lời đã xóa và workspace biến khỏi snapshot; yêu cầu mới được xếp hàng thì hiện là **đang chờ Herdr**. Workspace bạn đang đứng, hoặc có agent đang bận, không bị xóa.
- Xóa xong, OFA hiện kết quả (đã giải phóng bao nhiêu, mục nào bị bỏ qua và vì sao) rồi **quét lại từ đầu**; báo cáo cũ không bao giờ được vá lại.
- **Dòng lệnh**: `ofa cleanup open` mở ngăn rồi trả về ngay (ngăn đã mở thì để nguyên, vì đóng đi mở lại sẽ hủy lượt quét hoặc xóa đang chạy); `ofa cleanup [--wait GIÂY]` đọc trạng thái và báo cáo, không bao giờ tự quét hay mở giao diện. Không có lệnh xóa: xóa chỉ làm được ở hộp xác nhận của ngăn. Xem [docs/cli.md](cli.md).
- **Thiết bị SSH**: khi cửa sổ đang hiện một thiết bị SSH (Linux), ngăn quét thiết bị đó qua SSH, tiêu đề và hộp xác nhận ghi tên thiết bị. Chỉ có cache tool dev (theo bảng cố định), image Docker treo và build cache Docker; cache có chương trình đang dùng chỉ được liệt kê, không tick được. Lần xóa gắn với đúng thiết bị đã quét (id máy và lần khởi động): thiết bị khác, máy clone hay thiết bị đã khởi động lại thì không xóa gì và bảo quét lại; thiết bị không cho biết id thì chỉ liệt kê, không xóa được. Không bao giờ chạy gì bằng root hay `sudo` trên thiết bị. Mục thiết bị không xác nhận được là đã xóa hay chưa hiện riêng dưới "Có thể đã bị xoá". Chỉ người ở máy tính xác nhận xóa trên thiết bị SSH: điện thoại hiện tên thiết bị và chỉ xem, bấm xóa từ điện thoại bị từ chối ("Confirm a clean up on an SSH device at the computer"); `ofa cleanup` trả thêm `host`.
- **Tự dọn dẹp** (mặc định tắt, bật ở **Settings > Clean up**): sau mỗi lượt quét bạn bắt đầu trong ngăn, theo lịch (mỗi N giờ, 6 đến 2160), hoặc khi điện thoại bấm chạy ngay, OFA để AI chọn và chỉ xóa những mục an toàn: cache dựng lại được ngoài checkout đang mở, cache công cụ, log của người dùng, image Docker treo và build cache Docker, worktree sạch của PR đã merge. Không bao giờ xóa volume hay container Docker, không chạy gì bằng quyền root, không đụng Thùng rác, thư mục tạm, dữ liệu snap hay thứ có pane đang ở trong. Lần bật nào cũng hỏi xác nhận; bật bằng `ofa config set` hay sửa file cấu hình thì chưa chạy cho tới khi xác nhận trong Settings. Mỗi lượt chờ một khoảng đếm ngược hủy được, kiểm tra lại từng mục, và báo trước trên màn hình nền (kể cả khi đã tắt thông báo) trước khi xóa theo lịch. Lịch được kiểm tra 15 phút một lần, lần đầu sau khi mở app 10 phút, và bỏ qua khi máy chạy pin. Máy SSH chỉ được bật trên máy tính. `ofa cleanup auto` đọc trạng thái, lượt kế tiếp, lần bỏ qua gần nhất và lịch sử; không có lệnh bật, chạy hay hủy.

### 6.8. Phiên Claude (Claude session)

- Bấm icon **Claude session** trên thanh truy cập nhanh bên phải (giấu bằng `claude = false` trong `[right_bar]`). Ngăn trượt ra cho **ô đang focus** và đi theo khi bạn đổi ô. Mở ngăn này thì ngăn Clean up và popup orchestrator đóng lại; đóng bằng nút X, Escape, bấm nền mờ hoặc bấm icon lần nữa.
- **Môi trường**: profile Claude đang dùng (claude-swap), repo và nhánh/worktree. Khi các profile dùng chung một thư mục `projects` mà OFA không biết phiên thuộc profile nào, ngăn ghi "Profile: chưa biết" và không đọc cấu hình người dùng của profile nào.
- **Ngữ cảnh**: "Đã dùng X% · N / cửa sổ", thanh màu và các dòng Tin nhắn, System prompt + công cụ, File bộ nhớ, Skills, Vùng đệm tự nén, Còn trống. Chỉ tổng đã dùng là chính xác; phần chia là **ước tính**. Ngăn đọc lại đuôi transcript mỗi 5 giây khi đang mở và app ở phía trước.
- **Kết nối**: server MCP từ cấu hình user, project và local. Trạng thái thật (`claude mcp list`) chỉ chạy khi bạn bấm **Refresh**, mỗi lần một lượt, vì lệnh này có thể khởi động server của dự án.
- **Thay đổi**: pull request của nhánh (từ bộ nhớ đệm PR của OFA), nút mở PR và mở review.
- Chỉ dùng cho phiên Herdr local; cửa sổ SSH thì ngăn báo đang hiện máy khác và không đọc gì.
- **Lệnh**: ba nút `/profile`, `/mods`, `/tutien` mở bảng lệnh trên nhóm đó cho ô ngăn đang hiện (xem 6.9). Nút này có cả khi cửa sổ đang hiện máy SSH.

### 6.9. Lệnh claude-swap, /mods và /tutien

- Gõ `/profile`, `/mods` hoặc `/tutien` vào bảng lệnh (hoặc chọn bộ lọc **Claude**) để tìm các lệnh của plugin đó; nút trong ngăn Claude session mở đúng một nhóm. Lệnh được gõ vào **ô Claude đang focus**, trên máy này hay máy SSH đang chọn, và hiện ngay trong Claude.
- Lệnh có chỗ trống (số, tên profile, một dòng ghi chú) mở một form; giá trị sai thì form báo và không gõ gì. Tên profile của máy này hiện thành nút; tên có ký tự lệnh không mang được thì bị làm mờ.
- Lệnh thay đổi hay tiêu một thứ (mua đồ tu tiên, thêm luật, ghi chú, TODO) hỏi trước; lệnh xoá, thay thế hay cập nhật hỏi bằng hộp xác nhận đỏ. Hộp ghi máy, tab và **đúng chữ sẽ gõ**, và nhắc rằng chữ chưa gửi trong ô nhập của Claude sẽ đi cùng.
- Mục **Lệnh tuỳ chỉnh** của mỗi nhóm cho bạn gõ phần còn lại của lệnh (ví dụ `delete x`). Chỉ nhận từ gồm chữ cái, chữ số, `.`, `-`, `_`, và luôn hỏi bằng hộp đỏ. Lệnh mang token hay bí mật (`/profile add-token`, `api-key`, `login`…) không bao giờ được gõ.
- Lệnh ghi "mở trong pane" mở một bảng chọn trong Claude; làm tiếp trong pane đó.
- Danh mục được lấy từ claude-swap 0.13.1, terminal-polish 0.28.0 (`/mods`) và tutien 0.3.7. Máy SSH thiếu plugin hoặc chạy bản khác thì Claude báo lệnh không tồn tại.
- OFA không gõ khi Claude đang hỏi (permission, câu hỏi). Lệnh đổi tài khoản hay cập nhật bị từ chối khi Claude đang chạy; chờ Claude xong lượt rồi gửi lại.
- Trên app Android: menu bên trái có ba nhóm **Profile**, **Mods**, **Tu tiên**. Mỗi nhóm mở bảng lệnh có tìm kiếm, form và hộp xác nhận như trên máy tính, gõ vào agent Claude đang focus. Nếu mạng mất sau khi gửi, app báo "Lệnh có thể đã được gõ" và không tự gửi lại.

---

## 7. ⚡ Bảng Tra Cứu Toàn Bộ Phím Tắt & Lệnh OFA CLI

### 7.1. Bảng Phím Tắt Bàn Phím Đầy Đủ

| Thao tác | Linux / Windows | macOS | Mô tả |
| :--- | :--- | :--- | :--- |
| **Mở Tab mới** | `Ctrl + Shift + T` | `Cmd + T` | Khởi tạo 1 tab terminal mới |
| **Đóng Tab / Pane** | `Ctrl + Shift + W` | `Cmd + W` | Đóng tab hoặc ô chia đang active |
| **Chia đôi sang phải** | `Ctrl + Shift + D` | `Cmd + D` | Tách màn hình theo chiều dọc (Vertical Split) |
| **Chia đôi xuống dưới**| `Ctrl + Alt + Shift + D` | `Cmd + Shift + D` | Tách màn hình theo chiều ngang (Horizontal Split) |
| **Chế độ IDE** | `Ctrl + Shift + E` | `Cmd + Shift + E` | Bật/tắt cây thư mục, tab code ở trên và terminal ở dưới |
| **Chuyển đổi Tab** | `Ctrl + Tab` | `Ctrl + Tab` | Lướt tuần tự qua các tab đang mở |
| **Sao chép văn bản** | `Ctrl + Shift + C` | `Cmd + C` | Sao chép vùng chọn trong terminal |
| **Dán văn bản** | `Ctrl + Shift + V` | `Cmd + V` | Dán văn bản vào terminal |
| **Mở Cẩm Nang** | Menu Help › Hướng dẫn | Menu Help › Hướng dẫn | Mở cẩm nang này trên trình duyệt |
| **Xem Nhật ký Log** | `Ctrl + Shift + L` | `Cmd + Shift + L`| Mở cửa sổ theo dõi log chẩn đoán hệ thống |
| **Đóng Popover** | `Escape` | `Escape` | Đóng popover đang mở |

### 7.2. Danh Sách Lệnh OFA CLI Hoàn Chỉnh

| Lệnh | Ý nghĩa & Tham số |
| :--- | :--- |
| `ofa remote open` | Khởi động dịch vụ điều khiển từ xa và hiển thị mã QR ghép đôi điện thoại |
| `ofa remote close` | Đóng dịch vụ điều khiển từ xa |
| `ofa assist code < query.sql` | Hỏi trợ lý AI về văn bản từ stdin; tác vụ: `code`, `explain`, `condense`, `classify`, `decide`, `summarize` |
| `ofa theme "Tên Theme"` | Thay đổi nhanh theme giao diện (ví dụ: `ofa theme "Kanagawa Wave"`) |
| `ofa skills` | Xem danh sách 313 kỹ năng gói sẵn và trạng thái bật/tắt |
| `ofa skills enable --category <nhóm>` | Bật toàn bộ kỹ năng thuộc nhóm (marketing, seo, dev,...) |
| `ofa lessons` | Liệt kê các kinh nghiệm, bài học đã lưu lại cho dự án hiện tại |
| `ofa cleanup open`, `ofa cleanup --wait 300` | Mở ngăn Clean up trong cửa sổ của bạn, rồi đọc kết quả quét (không bao giờ xóa; xóa chỉ ở hộp xác nhận của ngăn) |
| `ofa cleanup auto` | Xem tự dọn dẹp đang bật gì, lượt kế tiếp, lần bỏ qua gần nhất và lịch sử (chỉ đọc; bật ở Settings > Clean up) |
| `ofa cleanup junk`, `ofa cleanup junk --list` | Xem dọn tiến trình rác đang bật gì, lượt kế tiếp, lịch sử, và với `--list` những gì một lượt sẽ cân nhắc dừng lúc này (chỉ đọc, không gửi tín hiệu; bật và chạy ngay ở Settings > Clean up) |
| `ofa docs` | Xuất dàn ý Markdown của repository kèm ước tính dung lượng token |
| `ofa company list` | Liệt kê các tổ chức / công ty đa agent đã cấu hình |
| `ofa company init <mẫu> --name <tên>` | Khởi tạo cấu hình công ty mới từ mẫu (dev, marketing,...) |
| `ofa status` | Kiểm tra tình trạng kết nối tới Herdr daemon và số lượng agent |
| `ofa stop` | Dừng khẩn cấp toàn bộ các autopilot và agent đang chạy |

---

> 💡 **Mẹo**: Bạn có thể mở cẩm nang này từ ứng dụng bất cứ lúc nào: click vào biểu tượng **Menu 3 dấu chấm (Hamburger)** ở góc trên thanh công cụ và chọn **"Hướng dẫn sử dụng"**. Cẩm nang mở trên trình duyệt.
