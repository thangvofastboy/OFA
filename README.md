<p align="center">
  <img src="assets/icons/herdr-ui-icon-badge.png" alt="Biểu tượng OFA" width="176" height="176">
</p>

<h1 align="center">OFA</h1>

<p align="center">
  <b>Native AI-Assisted Terminal & Multi-Agent Workspace Cockpit</b><br>
  <i>Xây dựng trên nền tảng Rust & GPUI GPU-Accelerated Engine</i>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Engine-Rust%20GPUI-dea584?logo=rust&logoColor=white" alt="Rust + GPUI">
  <img src="https://img.shields.io/badge/Platforms-macOS%20%7C%20Linux%20%7C%20Windows-6c63ff" alt="Nền tảng">
  <img src="https://img.shields.io/badge/Ngôn%20ngữ-Tiếng%20Việt%20%2F%20English-22c55e" alt="Ngôn ngữ">
  <img src="https://img.shields.io/badge/Skills-313%20gói%20sẵn-f59e0b" alt="313 skill">
  <img src="https://img.shields.io/badge/License-Apache--2.0-0ea5e9" alt="Apache-2.0">
</p>

<p align="center">
  <a href="docs/user-guide.md"><b>📖 Cẩm Nang Sử Dụng</b></a> ·
  <a href="docs/cli.md"><b>⚡ Dòng Lệnh CLI</b></a> ·
  <a href="docs/orchestrator.md"><b>🧭 Bàn Điều Phối</b></a> ·
  <a href="docs/multi-agent.md"><b>🤖 Đa Agent & Công Ty</b></a> ·
  <a href="docs/remote.md"><b>📱 Điều Khiển Từ Xa</b></a> ·
  <a href="AGENTS.md"><b>🛠️ Đóng Góp</b></a>
</p>

---

## 🌟 Giới Thiệu

**OFA** là ứng dụng desktop gốc (native) được tối ưu hóa bằng engine đồ họa **GPUI** (GPU-accelerated) trên Rust cho **macOS, Linux và Windows**. OFA kết nối trực tiếp với daemon [Herdr](https://herdr.dev/) cục bộ thông qua Unix domain socket nhị phân, tự vẽ trực tiếp các ô terminal của daemon mà không sử dụng Electron, WebKit hay bất kỳ trình giả lập TUI bọc lại nào.

> [!NOTE]
> **Tiến trình terminal độc lập**: Daemon Herdr nắm giữ toàn bộ trạng thái phiên làm việc và terminal ngầm. Bạn có thể đóng, thu nhỏ hoặc khởi động lại giao diện OFA bất kỳ lúc nào mà không lo tiến trình dài hạn bị gián đoạn hay mất dữ liệu.

<p align="center">
  <img src="docs/screenshots/workspaces.png" alt="Cửa sổ ứng dụng OFA" width="920">
</p>

---

## ✨ Điểm Nổi Bật & Tính Năng Đột Phá

| Biểu tượng | Nhóm Tính Năng | Chi Tiết Nổi Bật |
| :---: | :--- | :--- |
| ⚡ | **Terminal Gốc** | Vẽ trực tiếp qua GPU bằng engine GPUI. Chia ô đa chiều (Vertical, Horizontal, Trio Grid). |
| 🎨 | **Giao Diện Kính Lỏng (Liquid Glass)** | Bo góc mềm mại khí động học, hiệu ứng mờ nền desktop (Backdrop Blur xuyên thấu), và các theme dùng cả ngày (`Graphite`, `Midnight Navy`, `Porcelain`, `Kanagawa Wave`, `Vesper`). |
| 🏢 | **Mô Hình "Công Ty" Đa Agent** | Phân quyền vai trò, thiết lập trần ngân sách USD (`spend_cap_usd`), chuyển giao (`[[handoffs]]`) và chế độ tự chạy Autopilot với chính sách an toàn (`auto`, `confirm`, `deny`). |
| 📱 | **Mobile Remote PWA Thế Hệ Mới** | Biến điện thoại thành remote đa năng qua LAN/Tailscale: Dải phím nổi **Mobile Dev Quick Bar** (`ESC`, `Ctrl+C`, `Tab`, `|`,...), báo rung & push notification khi gặp Bell, khóa vân tay/Face ID & PIN 4 số. |
| 🤖 | **App Android OFA Remote** | App điện thoại gốc (APK) song song với PWA: xem và gõ vào terminal, quản lý workspace/tab/agent, mở tab mới, gửi ảnh và file, bubble chat nổi, widget, khóa vân tay. |
| 🧩 | **Lệnh claude-swap, /mods, /tutien** | Gõ `/profile`, `/mods` hoặc `/tutien` vào bảng lệnh, hoặc mở nhóm Profile, Mods, Tu tiên trong menu bên trái của app Android, để gõ lệnh plugin vào ô Claude đang focus, trên máy này hay máy SSH. Lệnh nguy hiểm và lệnh tuỳ chỉnh hỏi bằng hộp đỏ ghi máy, tab và đúng chữ sẽ gõ; lệnh mang bí mật không bao giờ được gõ. Xem [docs/user-guide.md](docs/user-guide.md#69-lệnh-claude-swap-mods-và-tutien). |
| 🧹 | **Dọn Rác Trong Một Ngăn** | Ngăn **Clean up** ở thanh bên phải quét worktree của PR đã merge, build cache trong các checkout, đồ thừa Docker, cache tool dev (cargo, npm, pip, Go, Gradle, Maven), cache ứng dụng trong `~/.cache`, Thùng rác và file tạm cũ trong `/tmp`, cache IDE/agent; trên Ubuntu thêm apt cache, gói thừa và kernel cũ, revision snap cũ, journal. Cửa sổ đang hiện thiết bị SSH thì quét thiết bị đó (cache tool dev, image Docker treo, build cache Docker), không bao giờ dùng root, chỉ xóa khi người ở máy tính xác nhận. Xem trước rồi tick chọn, nhóm cần quyền root chạy qua `pkexec`. Báo cáo sau khi chạy: dung lượng trống trước/sau, thanh màu từng nhóm, lệnh đang chạy, mục bị bỏ qua và lý do. |
| 🚀 | **Công Cụ Nâng Cao** | Sandbox cho lệnh kiểm tra gate (container dùng một lần, giới hạn RAM/CPU tùy chọn); nén output trước khi Explain; tự tạo checkpoint trước lệnh kiểm tra rủi ro. |
| 🎨 | **Giao Diện Tương Tác** | Chế độ năng lượng (Tiết kiệm điện, Cân bằng, Hiệu năng). |
| 🎙️ | **Nhập Lệnh Bằng Giọng Nói (trên điện thoại)** | Chạm micro trong PWA trên điện thoại để đọc yêu cầu bằng tiếng Việt / tiếng Anh, chuyển thành prompt của Agent. App desktop không có nhập giọng nói. |
| 🧰 | **Kho 313 Skill & Bài Học Dự Án** | 313 kỹ năng chuyên biệt chia làm 18 danh mục; lệnh `/redteam`, `/premortem`, `/tripwire`; `ofa lessons` ghi nhớ kinh nghiệm và `ofa docs` đọc dàn ý tiết kiệm token. |
| 📖 | **Cẩm Nang Sử Dụng** | Mục "Hướng dẫn sử dụng" trong menu Hamburger hoặc Window Menu mở [docs/user-guide.md](docs/user-guide.md) trên trình duyệt. |
| 🌏 | **Đa Ngôn Ngữ Song Ngữ Tức Thì** | Tiếng Việt & English, đổi ngôn ngữ ngay trong Cài đặt mà không cần khởi động lại app. |

---

## 🔀 Sơ Đồ Kiến Trúc Hoạt Động

```mermaid
flowchart TB
    subgraph Client["OFA Client (Native Rust + GPUI)"]
        UI["Cửa sổ UI, Renderer"]
        Bridge["Connection Bridge & Socket Scheduler"]
        Input["Semantic Input"]
        UI --- Input
        Input --- Bridge
    end

    subgraph Daemon["Herdr Local Daemon"]
        Sock[("herdr-client.sock")]
        Engine["Quản trị Session & Terminals"]
        Agents["Agent Processes & Shells"]
        Sock --- Engine --- Agents
    end

    subgraph Mobile["Thiết Bị Di Động (PWA Remote)"]
        PWA["Mobile Remote PWA"]
        Haptics["Dải phím Quick Bar & Rung Bell"]
        Security["Face ID / PIN Lock"]
        PWA --- Haptics
        PWA --- Security
    end

    subgraph CloudSources["Nguồn Dữ Liệu Đồng Bộ"]
        GitSrc["GitHub · Linear"]
    end

    Bridge <== "Bincode Wire Protocol" ==> Sock
    PWA <== "WebSocket / HTTP (LAN & Tailscale)" ==> Client
    GitSrc ==> UI
```

---

## 🚀 Khởi Động Nhanh

### 1. Khởi chạy Ứng dụng
```sh
# Chạy bản release tối ưu hóa
just run

# Hoặc chạy bản debug phục vụ phát triển
just run-debug

# Cài đặt file thực thi vào ~/.cargo/bin
just install
```

### 2. Dòng lệnh Điều khiển Thường Dùng
```sh
ofa remote open                 # Mở mã QR kết nối điều khiển từ xa bằng điện thoại
ofa skills                      # Xem kho 313 skill và trạng thái kích hoạt
ofa skills enable --category marketing   # Bật toàn bộ skill nhóm marketing
ofa lessons                     # Xem danh sách bài học, kinh nghiệm đã lưu của dự án
ofa docs                        # Xuất dàn ý Markdown của repository để tiết kiệm token
ofa assist "câu hỏi của bạn"    # Hỏi trợ lý AI về lỗi dòng lệnh hiện tại
ofa theme "Kanagawa Wave"       # Đổi nhanh theme giao diện sang Kanagawa Wave
ofa status                      # Kiểm tra trạng thái kết nối daemon và số lượng agent
ofa cleanup open                # Mở ngăn dọn rác và quét máy
ofa cleanup --wait 300          # Xem kết quả quét (chỉ đọc; việc xóa xác nhận trong app)
ofa cleanup auto                # Xem tự dọn dẹp: phạm vi đang bật, lượt kế tiếp, lịch sử (chỉ đọc)
ofa mcp config --client claude-code   # In lệnh `claude mcp add ofa -- ... mcp` để agent dùng công cụ của OFA qua MCP
```

> [!NOTE]
> **Máy chủ MCP**: `ofa mcp` cho Claude Code, Codex, Cursor hay Claude Desktop gọi các công cụ của OFA (cửa sổ, trang, ghi chú, pull request, bài học, checkpoint) với cùng phạm vi và hộp thoại như lệnh `ofa`. Mặc định tắt: bật **Settings > General > MCP server** (`[features] mcp = true`). Xem [docs/cli.md#mcp](docs/cli.md#mcp).

> [!NOTE]
> **Dọn rác an toàn**: chỉ xóa đúng những mục lần quét đã liệt kê, và kiểm tra lại từng mục ngay trước khi xóa. Không đi theo symlink, không vượt sang ổ hay mount point khác; Thùng rác và `/tmp` mặc định không được tick. Gỡ gói dùng `dpkg --remove` nên không gỡ lan sang gói khác và giữ lại cấu hình trong `/etc`; kernel đang chạy không bao giờ bị liệt kê.

---

## 🎨 Tùy Biến Giao Diện Kính Lỏng (Liquid Glass)

Bạn có thể tùy biến phong cách kính lỏng trong file `~/.config/herdr/config-gpui.local.toml`:

```toml
# Ngôn ngữ hiển thị ("vi" hoặc "en")
language = "vi"

# Bộ theme ưa thích
theme = "Midnight Navy"

# Hiệu ứng mờ nền desktop (Backdrop Blur)
[backdrop]
opacity = 0.85
blur = true

# Phông chữ dòng lệnh
font_family = "JetBrainsMono Nerd Font"
font_size = 14.0

# Bố cục Sidebar bên trái
[layout]
mode = "comfortable-rounded"
```

---

## ⚡ Bảng Phím Tắt Tiêu Biểu

| Phím tắt (Linux / Windows) | Phím tắt (macOS) | Hành động |
| :--- | :--- | :--- |
| `Ctrl + Shift + T` | `Cmd + T` | Mở tab terminal mới |
| `Ctrl + Shift + W` | `Cmd + W` | Đóng tab / pane hiện tại |
| `Ctrl + Shift + D` | `Cmd + D` | Chia đôi màn hình sang phải |
| `Ctrl + Shift + E` | `Cmd + E` | Chia đôi màn hình xuống dưới |
| `Ctrl + Shift + V` | `Cmd + V` | Dán văn bản vào terminal |
| `Ctrl + Tab` | `Ctrl + Tab` | Lướt chuyển đổi giữa các tab |
| `Ctrl + Shift + L` | `Cmd + Shift + L` | Mở cửa sổ theo dõi nhật ký log chẩn đoán |
| `Escape` | `Escape` | Đóng popover |

> 📖 Xem toàn bộ danh sách phím tắt và hướng dẫn tính năng tại [docs/user-guide.md](docs/user-guide.md).

---

## 🛠️ Cài Đặt Từ Mã Nguồn

Yêu cầu môi trường: **Rust / cargo** (phiên bản ghim trong `rust-toolchain.toml`), và Xcode Command Line Tools trên macOS. Trên **Ubuntu / Debian**, chạy script cài dependency đồ họa:

```sh
bash scripts/install-linux-deps.sh
```

Tiến hành clone và kiểm thử:
```sh
git clone https://github.com/thangvofastboy/OFA.git
cd OFA

# Kiểm tra code style, lint và toàn bộ bài test
just ci
```

---

## 📄 Giấy Phép & Ghi Công

Phát hành dưới giấy phép **Apache-2.0**. Xem chi tiết tại [LICENSE](LICENSE) và [NOTICE](NOTICE), cùng [ghi công giao thức upstream](crates/herdr-protocol/NOTICE.md).
Mã nguồn gốc fork từ [penso/herdr-gpui](https://github.com/penso/herdr-gpui).
