<p align="center">
  <img src="assets/icons/herdr-ui-icon-badge.png" alt="Biểu tượng OFA" width="176" height="176">
</p>

<h1 align="center">OFA</h1>

<p align="center">
  <b>Native AI-Assisted Terminal & Multi-Agent Workspace Cockpit</b><br>
  <i>Xây dựng trên nền tảng Rust & GPUI GPU-Accelerated Engine — Tốc độ 120 FPS siêu mượt mà</i>
</p>

<p align="center">
  <a href="https://github.com/thangvofastboy/OFA/actions/workflows/ci.yml"><img src="https://github.com/thangvofastboy/OFA/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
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
  <a href="docs/config-sync.md"><b>☁️ Đồng Bộ Cấu Hình</b></a> ·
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
| ⚡ | **Terminal Gốc Siêu Tốc** | Vẽ trực tiếp qua GPU bằng engine GPUI, tần số quét 120 FPS, độ trễ gõ phím cực thấp (< 5ms). Chia ô đa chiều (Vertical, Horizontal, Trio Grid). |
| 🎨 | **Giao Diện Kính Lỏng (Liquid Glass)** | Bo góc mềm mại khí động học, hiệu ứng mờ nền desktop (Backdrop Blur xuyên thấu), và 6 theme xu hướng (`Deep Ocean Glass`, `Kanagawa Wave`, `Vesper`, `Material Oceanic`, `Retro Synthwave 84`, `Retro Amber CRT`). |
| 💡 | **AI Ghost-Suggest & Replay Scrubber** | Tự động phát hiện ngữ cảnh dự án (Git, Cargo, pnpm/npm) và gợi ý lệnh mờ trước con trỏ (chấp nhận bằng phím `Tab` hoặc `→`). Kéo thanh trượt dòng thời gian tua lại log terminal trong quá khứ. |
| 🛠️ | **Bắt Lỗi Tự Động & Lệnh Tự Nhiên (??)** | Tự động chẩn đoán lỗi Rust/Node/Python/Git và tạo prompt sửa lỗi 1-click; dịch `?? <câu hỏi>` ra lệnh shell; Micro-Checkpoints hoàn tác an toàn trước lệnh nguy hiểm. |
| 🤖 | **Điều Phối Agent & Interactive Diff** | Trình duyệt Diff trực quan với thao tác 1-click **Approve** / **Reject** code do Agent đề xuất. Chuỗi quy trình liên hoàn tự động hóa (`Plan ➔ Code ➔ Review ➔ Test ➔ Notify`). |
| 📡 | **Live War Room & Peer Review** | Phòng tác chiến giám sát đa Agent song song trên các worktree độc lập; quy trình Agent QA/Security tự động phản biện chéo code trước khi merge. |
| 🏢 | **Mô Hình "Công Ty" Đa Agent** | Phân quyền vai trò, thiết lập trần ngân sách USD (`spend_cap_usd`), chuyển giao (`[[handoffs]]`) và chế độ tự chạy Autopilot với chính sách an toàn (`auto`, `confirm`, `deny`). |
| 🔒 | **Local LLM (Ollama) & Secret Shield** | Kết nối trực tiếp Ollama chạy offline 100%, 0 USD chi phí token; lá chắn Secret Shield tự động che mờ API Key/Token/Private Key trên màn hình stream. |
| 📱 | **Mobile Remote PWA Thế Hệ Mới** | Biến điện thoại thành remote đa năng qua LAN/Tailscale: Dải phím nổi **Mobile Dev Quick Bar** (`ESC`, `Ctrl+C`, `Tab`, `|`,...), báo rung & push notification khi gặp Bell, khóa vân tay/Face ID & PIN 4 số. |
| 🔌 | **Ports Dashboard, Scratchpad & Audio** | Tự động nhận diện và phân loại cổng web (3000, 5173, 8080); sổ tay Scratchpad lưu snippet tái sử dụng; âm thanh gõ phím cơ học và chuông báo hoàn thành task. |
| 📋 | **Clipboard History & Bookmarks** | Ghi nhớ lịch sử copy, ghim (bookmark) các đoạn text quan trọng, tự động loại bỏ mục cũ chưa bookmark và dọn dẹp 1 chạm. |
| 🚀 | **Bộ 5 Siêu Tính Năng Đột Phá** | Visual Git Graph Canvas (DAG rebase kéo thả 120 FPS), Live Agent Ghost Cursor (con trỏ ảo thời gian thực & chống xung đột dòng), Instant Devcontainer Sandbox (cgroups RAM/CPU isolation), Semantic Context Compressor (tiết kiệm 70-80% token LLM), Agent Voice Debrief (báo cáo tóm tắt qua giọng nói). |
| 🎨 | **Đỉnh Cao Giao Diện Tương Tác** | HUD Mini-Map Radar (ánh xạ lỗi/warning & click nhảy dòng), Cyberpunk 8-Way Radial Action Wheel (vẩy chuột siêu tốc), Aurora Ambient Glow (viền cực quang thở/cảnh báo), PiP Floating Panes (cửa sổ nổi Always-on-Top), Infinite Canvas 2D (khung vẽ vô cực), Zen Focus Mode (tự động làm mờ xung quanh). |
| 🎙️ | **Nhập Lệnh Bằng Giọng Nói** | Nhấn `Ctrl + Shift + V` hoặc chạm micro trên điện thoại để đọc yêu cầu bằng tiếng Việt / tiếng Anh, chuyển đổi trực tiếp thành prompt của Agent. |
| 🧰 | **Kho 313 Skill & Bài Học Dự Án** | 313 kỹ năng chuyên biệt chia làm 18 danh mục; lệnh `/redteam`, `/premortem`, `/tripwire`; `ofa lessons` ghi nhớ kinh nghiệm và `ofa docs` đọc dàn ý tiết kiệm token. |
| 📖 | **Cẩm Nang Tra Cứu Tích Hợp Native** | Cửa sổ Hướng Dẫn Sử Dụng Native chia 6 tab trực quan, mở nhanh từ menu Hamburger hoặc Window Menu. |
| 🌏 | **Đa Ngôn Ngữ Song Ngữ Tức Thì** | Tiếng Việt & English, đổi ngôn ngữ ngay trong Cài đặt mà không cần khởi động lại app. |

---

## 🔀 Sơ Đồ Kiến Trúc Hoạt Động

```mermaid
flowchart TB
    subgraph Client["OFA Client (Native Rust + GPUI)"]
        UI["Cửa sổ UI, Renderer, Cẩm Nang Native"]
        Bridge["Connection Bridge & Socket Scheduler"]
        Input["Semantic Input, Ghost-Suggest & Diff Viewer"]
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
        GitSrc["GitHub · GitLab · Beads · Linear · Jira"]
        Supabase["Đồng bộ Cấu hình Công ty (Supabase)"]
    end

    Bridge <== "Bincode Wire Protocol" ==> Sock
    PWA <== "WebSocket / HTTP (LAN & Tailscale)" ==> Client
    GitSrc ==> UI
    Supabase <==> Bridge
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
ofa sync open                   # Mở cửa sổ đồng bộ cấu hình qua đám mây
ofa status                      # Kiểm tra trạng thái kết nối daemon và số lượng agent
```

---

## 🎨 Tùy Biến Giao Diện Kính Lỏng (Liquid Glass)

Bạn có thể tùy biến phong cách kính lỏng trong file `~/.config/herdr/config-gpui.local.toml`:

```toml
# Ngôn ngữ hiển thị ("vi" hoặc "en")
language = "vi"

# Bộ theme ưa thích
theme = "Deep Ocean Glass"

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
| `Tab` hoặc `→` | `Tab` hoặc `→` | Chấp nhận toàn bộ câu lệnh gợi ý AI Ghost-Text |
| `Ctrl + Shift + V` | `Cmd + Shift + V` | Đọc yêu cầu bằng giọng nói giao việc cho Agent |
| `Ctrl + Tab` | `Ctrl + Tab` | Lướt chuyển đổi giữa các tab |
| `Ctrl + Shift + L` | `Cmd + Shift + L` | Mở cửa sổ theo dõi nhật ký log chẩn đoán |
| `Escape` / `Ctrl + W` | `Escape` / `Cmd + W` | Đóng cửa sổ cẩm nang hoặc popover |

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
