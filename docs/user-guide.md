# 📖 Cẩm Nang Hướng Dẫn Sử Dụng Toàn Diện OFA

Chào mừng bạn đến với **OFA** — Native AI-assisted Terminal & Multi-Agent Workspace Orchestrator thế hệ mới. Được xây dựng trên nền tảng Rust và GPU-accelerated engine GPUI, OFA đem lại trải nghiệm dòng lệnh siêu tốc 120 FPS kết hợp cùng khả năng điều phối đội ngũ AI Agent chuyên nghiệp.

---

## 📑 Mục Lục
1. [🌟 Tổng Quan Kiến Trúc & Cài Đặt](#1--tổng-quan-kiến-trúc--cài-đặt)
2. [🎨 Giao Diện Kính Lỏng (Liquid Glass) & Hệ Thống Theme](#2--giao-diện-kính-lỏng-liquid-glass--hệ-thống-theme)
3. [💻 Quản Trị Terminal, Worktree & Không Gian Làm Việc](#3--quản-trị-terminal-worktree--không-gian-làm-việc)
4. [🤖 Trợ Lý AI, Bàn Điều Phối & Đội Ngũ Agent (Orchestrator)](#4--trợ-lý-ai-bàn-điều-phối--đội-ngũ-agent-orchestrator)
5. [📱 Điều Khiển Từ Xa Di Động (Remote PWA) & Dịch Chuyển (Teleport)](#5--điều-khiển-từ-xa-di-động-remote-pwa--dịch-chuyển-teleport)
6. [📊 Tiện Ích Lập Trình Viên, Siêu Tính Năng & Giao Diện Đột Phá](#6--tiện-ích-lập-trình-viên-siêu-tính-năng--giao-diện-đột-phá)
   - [6.7. Quản Lý Lịch Sử Clipboard & Bookmark Nội Dung](#67-quản-lý-lịch-sử-clipboard--bookmark-nội-dung)
   - [6.8. Bộ 5 Siêu Tính Năng Đột Phá (Next-Gen Superpowers)](#68-bộ-5-siêu-tính-năng-đột-phá-next-gen-superpowers)
   - [6.9. Bộ 6 Đỉnh Cao Giao Diện Tương Tác (Next-Gen UI/UX Suite)](#69-bộ-6-đỉnh-cao-giao-diện-tương-tác-next-gen-uiux-suite)
7. [⚡ Bảng Tra Cứu Toàn Bộ Phím Tắt & Lệnh OFA CLI](#7--bảng-tra-cứu-toàn-bộ-phím-tắt--lệnh-ofa-cli)

---

## 1. 🌟 Tổng Quan Kiến Trúc & Cài Đặt

### 1.1. Nguyên Lý Thiết Kế: Decoupled Daemon & Client
- **Tiến trình độc lập hoàn toàn**: OFA kết nối trực tiếp đến daemon **Herdr** cục bộ thông qua Unix domain socket nhị phân (`herdr-client.sock`). 
- **Không bao giờ mất phiên làm việc**: Daemon Herdr nắm giữ toàn bộ trạng thái tiến trình terminal, shell và background agent. Đóng cửa sổ OFA, tắt máy ảo GUI hoặc khởi động lại client thì mọi tiến trình terminal và agent vẫn chạy ngầm liên tục mà không hề bị ngắt quãng.
- **Engine đồ họa GPUI**: Render trực tiếp bằng GPU, không sử dụng Electron hay web view nặng nề, loại bỏ hoàn toàn độ trễ gõ phím (input latency < 5ms).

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

### 2.2. Hệ Thống 6 Theme Xu Hướng & Retro
Chuyển đổi tức thì trong **Cài đặt › Giao diện** hoặc dùng lệnh `ofa theme "Tên Theme"`:
1. 🌊 **`Deep Ocean Glass`**: Tông màu đại dương xanh thẳm dạ quang huyền bí, tối ưu hóa cho phong cách kính lỏng.
2. 🌊 **`Kanagawa Wave`**: Tông màu nghệ thuật sóng biển Nhật Bản cổ điển, dịu mắt và thanh lịch cho ngày làm việc dài.
3. 🖤 **`Vesper`**: Nền đen OLED tuyền tối giản với điểm nhấn vàng cam ấm cúng.
4. 🧊 **`Material Oceanic`**: Phong cách thiết kế Google Material Design chuẩn mực cho lập trình viên.
5. 🌆 **`Retro Synthwave 84`**: Tông neon cyberpunk hồng tím (neon magenta & cyan) phong cách thập niên 80.
6. 📺 **`Retro Amber CRT`**: Giả lập màn hình đèn phosphor màu hổ phách ấm áp của máy tính cổ điển.

### 2.3. Bộ Chuyển Nhanh Chế Độ Xem (1-Click Quick View)
Nút chuyển nhanh dạng 3 biểu tượng nằm ngay cạnh thanh tìm kiếm ở Sidebar bên trái:
- 📋 **Comfortable (List)**: Danh sách chuẩn đầy đủ, hiển thị chi tiết tên repo, nhánh git và chỉ báo trạng thái.
- 🗂️ **Orca (Cards)**: Dạng thẻ card bo góc nổi bật, hiển thị metadata host, PR liên quan và avatar người dùng.
- 📑 **Compact-rounded (Minimalist)**: Thu nhỏ tối đa chiều cao từng hàng, phù hợp với màn hình laptop nhỏ hoặc khi quản lý hàng chục dự án cùng lúc.

---

## 3. 💻 Quản Trị Terminal, Worktree & Không Gian Làm Việc

### 3.1. Gợi Ý Lệnh AI Mờ Thông Minh (Ghost-Text Suggestions)
- Tự động quét và phát hiện loại dự án trong thư mục làm việc hiện hành:
  - **Git Repo**: Gợi ý các lệnh `git status`, `git diff`, `git add .`, `git push origin main`.
  - **Rust Project (`Cargo.toml`)**: Gợi ý `cargo check`, `cargo test`, `cargo build --release`.
  - **NodeJS / Web (`package.json`)**: Gợi ý `pnpm dev`, `npm run build`, `yarn test`.
  - **OFA Environment**: Gợi ý `ofa remote open`, `ofa assist`, `ofa status`.
- Đoạn lệnh gợi ý hiển thị chữ mờ ngay trước con trỏ. Nhấn phím `Tab` hoặc phím `Mũi tên phải (→)` để tự động điền toàn bộ lệnh mà không cần gõ phím.

### 3.2. Tua Ngược Lịch Sử Terminal (Session Replay Scrubber)
- Bộ đệm vòng ring-buffer lưu trữ liên tục các khung hình terminal trong quá khứ.
- Kéo thanh trượt dòng thời gian (Scrubber) để tua ngược xem lại output log biên dịch, stack trace lỗi trước đó mà không ảnh hưởng tới tiến trình đang chạy ở hiện tại.

### 3.3. Chia Màn Hình Linh Hoạt (Split Panes) & Mẫu Layout
- **Chia đôi linh hoạt**: Dùng phím tắt hoặc chuột kéo thả tab để chia đôi màn hình sang phải (`Ctrl+Shift+D`) hoặc xuống dưới (`Ctrl+Shift+E`).
- **Mẫu bố cục sẵn có (Layout Presets)**:
  - *Full Terminal*: 1 màn hình dòng lệnh duy nhất.
  - *Side-by-Side*: Chia đôi 1 bên viết code, 1 bên theo dõi log/agent.
  - *Trio Grid*: 1 màn hình lớn bên trái và 2 màn hình phụ xếp chồng bên phải.

### 3.4. Quản Lý Git Worktree & Branch Song Song
- Tạo và chuyển đổi giữa các git worktree chỉ bằng 1 cú click.
- Mỗi worktree hoạt động độc lập trên thư mục riêng, cho phép bạn làm việc trên nhiều nhánh (`feature`, `bugfix`, `hotfix`) cùng lúc mà không phải stash hay checkout đè lên nhau.

### 3.5. Điểm Khôi Phục Phiên (Checkpoints & Snapshots)
- Lưu lại trạng thái của toàn bộ cửa sổ, tab và đường dẫn làm việc thành các Checkpoint.
- Khi cần phục hồi ngữ cảnh dự án cũ, chỉ cần chọn Checkpoint tương ứng để tái hiện toàn bộ không gian làm việc.

### 3.6. Tab Trình Duyệt Web Tích Hợp (In-App Browser Tabs)
- Mở trang web hoặc giao diện preview ứng dụng web ngay cạnh terminal:
  ```bash
  ofa browser open http://localhost:3000
  ```
- Tiết kiệm thao tác chuyển đổi qua lại giữa trình duyệt Chrome và Terminal.

### 3.7. Bắt Lỗi Compiler Tự Động & 1-Click "Fix with AI" (Error Auto-Diagnosis)
- Khi terminal chạy lệnh thất bại (Rust compiler `error[E....]`, Node.js stack trace, Python exception, Git merge conflict):
  - OFA tự động phân tích output và phát hiện mã lỗi, hiển thị chip thông minh gợi ý:  
    `🔴 Phát hiện lỗi compiler ➔ [Sửa ngay với AI]`
  - Nhấp chuột để tự động soạn prompt ngữ cảnh đầy đủ, kích hoạt Agent phân tích và đề xuất bản vá code trên Diff Viewer.

### 3.8. Dịch Ngôn Ngữ Tự Nhiên Ra Lệnh Shell (`??` và `how to:`)
- Gõ trực tiếp `?? <câu hỏi>` hoặc `how to: <câu hỏi>` vào dòng lệnh:
  - `?? revert commit vừa push giữ nguyên file` ➔ tự động dịch thành `git reset --soft HEAD~1`.
  - `?? list open ports` ➔ tự động dịch thành `lsof -i -P -n | grep LISTEN`.
- Giúp bạn thao tác dòng lệnh tự tin mà không cần nhớ hết các cờ tham số phức tạp.

### 3.9. Lá Chắn Hoàn Tác An Toàn (Micro-Checkpoints & Safe Undo)
- Khi bạn nhập các lệnh có tính hủy diệt (`rm -rf`, `git reset --hard`, `drop table`, `git clean -fd`):
  - OFA tự động lưu một Micro-Checkpoint trong bộ nhớ đệm trước khi lệnh chạy, kèm khuyến cáo an toàn.
  - Hỗ trợ phục hồi nhanh nếu thao tác ngoài ý muốn.

---

## 4. 🤖 Trợ Lý AI, Bàn Điều Phối & Đội Ngũ Agent (Orchestrator)

### 4.1. Trình Duyệt Diff & Phê Duyệt Tương Tác (Interactive Diff Viewer)
- Khi AI Agent đề xuất thay đổi tệp mã nguồn:
  - Bảng so sánh hiển thị trực quan các tệp thay đổi, số dòng thêm và số dòng xóa.
  - Tô màu rõ ràng: **Xanh lục (+)** cho dòng code mới, **Đỏ (-)** cho dòng code cũ bị gỡ bỏ.
  - Phê duyệt 1 chạm: Nhấn **Approve** để chấp thuận ghi đè vào tệp, hoặc **Reject** để từ chối và yêu cầu Agent tối ưu lại.

### 4.2. Chuỗi Quy Trình Tự Động Hóa (Agent Pipelines)
- Xâu chuỗi nhiều Agent thành một dây chuyền làm việc khép kín:
  $$\text{Plan} \longrightarrow \text{Code} \longrightarrow \text{Review} \longrightarrow \text{Test} \longrightarrow \text{Notify}$$
- Tự động chuyển giao artifact và kết quả của bước trước sang làm input cho bước tiếp theo.
- Theo dõi tiến độ trực quan với 4 trạng thái: `Pending` ➔ `Running` ➔ `Completed` / `Failed`.

### 4.3. Bàn Điều Phối (Orchestrator) & Bảng Kanban
- Đồng bộ hóa các Issue và Pull Request từ nhiều nguồn: **GitHub**, **GitLab**, **Beads**, **Linear**, và **Jira**.
- Bảng Kanban tự động chia thành 6 làn trực quan:
  - 📥 **Backlog**: Các công việc đang chờ.
  - 📋 **Ready**: Công việc đã sẵn sàng phân bổ cho Agent.
  - ⚙️ **Building**: Agent đang tích cực viết code trong terminal.
  - ⚠️ **Attention**: Công việc gặp lỗi hoặc cần người dùng can thiệp nhập dữ liệu.
  - 🔍 **Review**: Đã xong việc, chờ bạn duyệt code và chạy test.
  - ✅ **Done**: Công việc đã hoàn tất và được merge vào nhánh chính.

### 4.4. Mô Hình "Công Ty" Đa Agent (Multi-Agent Organization)
- Thiết lập cơ cấu tổ chức đội ngũ Agent trong tệp cấu hình `companies/<slug>.toml`:
  - **Phân vai (Roles)**: Tech Lead, Backend Dev, Frontend Dev, QA Engineer, Security Auditor.
  - **Trần ngân sách (`spend_cap_usd`)**: Giới hạn chi phí tối đa cho từng Agent hoặc toàn bộ phiên làm việc.
  - **Chuyển giao việc (`[[handoffs]]`)**: Tự động chuyển giao task cho Agent cấp trên hoặc Agent chuyên trách khi gặp sự cố.
  - **Tác vụ định kỳ (Routines)**: Lên lịch cron tự động chạy các task bảo trì, quét bảo mật, hoặc cập nhật dependency.

### 4.5. Chế Độ Tự Chạy Autopilot & Cổng Kiểm Soát (Quality Gates)
- **3 cấp độ quyền hạn**:
  - `auto`: Tự động thực thi không cần hỏi.
  - `confirm`: Mở hộp thoại yêu cầu người dùng bấm duyệt trước khi thực hiện (áp dụng cho các hành động push branch, mở PR, merge code).
  - `deny`: Tuyệt đối không cho phép Agent thực hiện.
- **Cổng chất lượng bắt buộc (Gates)**: Cổng `checks` (linter/format), cổng `e2e` (test đầu-cuối), và cổng `code_review` chặn không cho phép hoàn tất việc nếu chưa đạt tiêu chuẩn.

### 4.6. Thư Viện 313 Skill & Bộ Bài Học (Lessons)
- Tích hợp sẵn **313 skill chuyên sâu** chia thành 18 danh mục (Lập trình, Marketing, SEO, Thiết kế, Pháp lý,...).
- Bật/tắt nhanh bằng lệnh CLI:
  ```bash
  ofa skills enable --category marketing
  ```
- **Bài học dự án (`ofa lessons`)**: Lưu trữ các quy tắc và kinh nghiệm đã học giữa các phiên làm việc để Agent không lặp lại sai lầm cũ.
- **Dàn ý tài liệu (`ofa docs`)**: Trích xuất dàn ý Markdown của repository để Agent nắm cấu trúc dự án mà không tốn token đọc toàn bộ mã nguồn.

### 4.7. Ra Lệnh Bằng Giọng Nói (Voice Input)
- Nhấn giữ tổ hợp phím `Ctrl + Shift + V` (hoặc nhấn nút Microphone trên PWA di động) để đọc câu lệnh bằng tiếng Việt hoặc tiếng Anh.
- Giọng nói được chuyển đổi tức thì thành văn bản và truyền thẳng vào prompt của Agent.

### 4.8. Phòng Điều Hành Tác Chiến Nhiều Agent (Live War Room Monitor)
- Theo dõi tập trung toàn bộ các Agent đang chạy song song trên các git worktree độc lập.
- Thống kê thời gian thực: Mức tiêu thụ CPU/RAM, nhánh git đang làm việc, trạng thái (`Planning`, `Coding`, `Testing`, `WaitingReview`, `Idle`) và 5 dòng log gần nhất.
- Hỗ trợ giám sát sức khỏe toàn bộ "công ty" Agent cùng lúc trên một màn hình tổng thể.

### 4.9. Chế Độ Phản Biện Chéo Giữa Các Agent (Agent Peer Review Loop)
- Thiết lập quy trình tự động: Agent Coder viết code ➔ tự động chuyển giao sang Agent QA/Security để rà soát.
- Agent Reviewer đưa ra nhận xét: Nếu có thiếu sót, hệ thống tự động yêu cầu Agent Coder sửa lại với số lượt lặp giới hạn (max iterations) trước khi báo cho bạn duyệt lần cuối.

### 4.10. Tích Hợp AI Cục Bộ (Local LLM qua Ollama) & Chế Độ Offline
- Hỗ trợ kết nối trực tiếp với daemon Ollama cục bộ (`http://127.0.0.1:11434`):
  - Chạy các model mạnh mẽ như `qwen2.5-coder`, `deepseek-coder`, `llama3.3`.
  - Hoạt động 100% offline không cần internet, 0 USD token, bảo mật toàn bộ mã nguồn nội bộ doanh nghiệp.

### 4.11. Lá Chắn Chống Rò Rỉ Bí Mật (Secret & API Key Leaks Shield)
- Tự động rà soát buffer terminal và git commits theo thời gian thực:
  - Phát hiện các mẫu token nhạy cảm: AWS Access Keys (`AKIA...`), GitHub PAT (`ghp_...`), OpenAI Key (`sk-...`), Slack token, SSH Private Key.
  - Tự động thay thế bằng chuỗi `[REDACTED_SECRET]` và gắn nhãn cảnh báo đỏ để tránh vô tình lộ thông tin bảo mật lên màn hình stream hoặc git repo.

---

## 5. 📱 Điều Khiển Từ Xa Di Động (Remote PWA) & Dịch Chuyển (Teleport)

### 5.1. Ghép Đôi Điện Thoại Qua PWA
1. Chạy lệnh mở cổng ghép đôi trên máy tính:
   ```bash
   ofa remote open
   ```
2. Ứng dụng sẽ hiển thị mã QR cùng dãy 6 chữ số xác thực.
3. Dùng camera điện thoại quét mã QR (hỗ trợ cả mạng LAN nội bộ và mạng an toàn Tailscale).
4. Nhập 6 chữ số và chọn **"Thêm vào Màn hình chính" (Add to Home Screen)** để sử dụng như app native độc lập.

### 5.2. Các Tính Năng Đột Phá Trên Mobile Remote
- ⌨️ **Mobile Dev Quick Bar**: Dải phím nổi tiện lợi phía trên bàn phím ảo gồm các phím lập trình thiết yếu (`ESC`, `Ctrl+C`, `Tab`, `|`, `~`, `/`, `-`, `↑`, `↓`) cùng các macro 1 chạm (`git status`, `cargo test`, `pnpm dev`, `clear`). Có phản hồi xúc giác rung nhẹ (Haptics) mỗi khi chạm phím.
- 🔔 **Cảnh Báo Chuông Terminal & Thông Báo Đẩy**: Khi terminal kích hoạt mã chuông Bell (`\x07`) hoặc khi Agent chạy xong bài test, điện thoại sẽ tự động phát rung và gửi Web Notification.
- 🔒 **Khóa Ứng Dụng Sinh Trắc Học & Mã PIN (App Lock)**: Khóa màn hình terminal bằng Touch ID, Face ID (WebAuthn) hoặc mã PIN 4 chữ số bí mật để bảo vệ mã nguồn khi bạn rời khỏi điện thoại.
- 🎙️ **Micro Nhập Lệnh Giọng Nói**: Đọc câu lệnh trực tiếp từ điện thoại vào terminal máy tính.

### 5.3. Dò Tìm Thiết Bị (Device Discovery) & Dịch Chuyển (Teleport)
- Tự động dò tìm các thiết bị chạy Herdr daemon trong cùng mạng LAN qua mDNS hoặc các máy chủ SSH đã lưu.
- **Teleport (Dịch chuyển Không Gian)**: Chuyển toàn bộ phiên làm việc, tab và tiến trình terminal từ máy này sang máy khác trên mạng một cách mượt mà.

---

## 6. 📊 Tiện Ích Lập Trình Viên, Siêu Tính Năng & Giao Diện Đột Phá

### 6.1. Giám Sát Tải Hệ Thống (System Load)
- Theo dõi theo thời gian thực mức tiêu thụ CPU, RAM, GPU và tốc độ đọc/ghi I/O của toàn bộ các tiến trình terminal và agent.
- Cảnh báo trực quan khi tiến trình chiếm dụng quá nhiều bộ nhớ hoặc vượt ngưỡng ngân sách chi tiêu của công ty.

### 6.2. Cửa Sổ Nhật Ký Chẩn Đoán (Diagnostics & Log Window)
- Mở nhanh bằng phím tắt `Ctrl + Shift + L` (hoặc từ menu Hamburger).
- Xem toàn bộ log giao tiếp giữa OFA client và Herdr daemon, lọc theo cấp độ `INFO`, `WARN`, `ERROR` phục vụ việc debug lỗi kết nối.

### 6.3. Đồng Bộ Cấu Hình Đám Mây (Config Sync)
- Đồng bộ an toàn các tệp cấu hình công ty, danh sách vai trò và phím tắt thông qua Supabase:
  ```bash
  ofa sync open
  ```
- Có cơ chế kiểm tra tính toàn vẹn và tự động tạo tệp sao lưu `.bak` trước khi áp dụng cấu hình mới.

### 6.4. Bảng Quản Lý Port & Health Check Lập Trình Viên
- Tự động nhận diện các cổng mạng đang mở (`3000`, `5173`, `8080`, `5432`):
  - Phân loại rõ ràng: Frontend Web, Backend API, Database, Telemetry.
  - Cung cấp thao tác nhanh: Mở trên Browser tab tích hợp, hoặc tạo lệnh curl kiểm tra tình trạng dịch vụ.

### 6.5. Sổ Tay Ghi Chú Nổi (Scratchpad Snippets)
- Ngăn kéo lưu trữ nhanh các đoạn script, query SQL, curl command thường dùng:
  - Gắn thẻ tag (`#curl`, `#sql`, `#docker`) để tìm kiếm nhanh.
  - Chèn trực tiếp nội dung snippet vào con trỏ terminal chỉ với 1 cú click.

### 6.6. Hiệu Ứng Âm Thanh Cơ Học & Ambient Chimes
- Âm thanh phản hồi khi gõ phím cơ học tùy chọn (Mechanical clicky/thocky) tăng cảm hứng lập trình.
- Chuông âm thanh báo hiệu khi build hoàn tất, bài test thành công, hoặc khi Agent cần bạn chú ý.

### 6.7. Quản Lý Lịch Sử Clipboard & Bookmark Nội Dung
- **Tự động lưu lịch sử copy**: Mọi văn bản sao chép trong terminal hoặc giao diện đều được tự động lưu vào ngăn nhớ tạm.
- **Bookmark (Ghim) nội dung quan trọng**: Đánh dấu sao các lệnh quan trọng, SSH key, token cấu hình hoặc query dài để bảo vệ vĩnh viễn khỏi bị xóa đè.
- **Cấu hình dung lượng lưu trữ (`max_items`)**: Tùy chỉnh số lượng đoạn văn bản tối đa muốn lưu (mặc định 50 đoạn). Khi đầy bộ nhớ, hệ thống tự động loại bỏ các đoạn cũ nhất chưa bookmark (`auto_prune`).
- **Dọn dẹp thông minh 1 chạm (`clear_unbookmarked`)**: Xóa sạch toàn bộ các đoạn văn bản rác phát sinh tạm thời, bảo tồn nguyên vẹn 100% các đoạn đã bookmark.

### 6.8. Bộ 5 Siêu Tính Năng Đột Phá (Next-Gen Superpowers)
- **Visual Git Graph & Interactive Rebase Canvas**: Cây Git đồ họa 120 FPS vẽ DAG commit. Hỗ trợ kéo thả rebase, squash, reword commit trực quan và sinh script `git-rebase-todo` chuẩn xác.
- **Live Agent Ghost Cursor & Pair Programming**: Hiển thị con trỏ ảo thời gian thực của Agent kèm bong bóng suy nghĩ (`thought_bubble`), chủ động cảnh báo xung đột khi hai agent chỉnh sửa gần nhau.
- **Instant Devcontainer & Docker Sandbox**: Tự động spawn container cô lập (cgroups RAM/CPU, bind mount workspace) chạy ngầm cho từng worktree, bảo vệ máy host.
- **Semantic Context Compressor & Token Saver**: Bộ nén ngữ cảnh thông minh, tự động lọc sạch spinner/progress bar và trích xuất nguyên nhân lỗi cốt lõi, tiết kiệm tới 70-80% token LLM.
- **Agent Voice Debrief & Audio Walkthrough**: Tự động sinh kịch bản SSML tóm tắt kết quả công việc và bài test qua giọng nói, giúp lập trình viên nghe debrief rảnh tay.

### 6.9. Bộ 6 Đỉnh Cao Giao Diện Tương Tác (Next-Gen UI/UX Suite)
- **HUD Mini-Map & Semantic Heatmap Radar**: Thanh radar cuộn GPU dọc mép phải ánh xạ 10.000+ dòng scrollback thành các vệt màu phân cấp (Đỏ lỗi, Vàng cảnh báo, Xanh thành công), click dịch chuyển tức thời.
- **Cyberpunk 8-Way Radial Action Wheel**: Bánh xe thao tác nhanh tỏa tia 8 hướng mở quanh con trỏ chuột, hỗ trợ vẩy chuột nhanh để chia màn hình, mở Scratchpad, hỏi AI, hoặc kích hoạt Git Canvas.
- **Aurora Ambient Border Glow**: Viền cực quang GPU chuyển động nhịp nhàng (Breathing Pulse tím khi Agent suy nghĩ, Xanh emerald loang mềm khi hoàn thành, Đỏ neon cảnh báo lỗi).
- **Picture-in-Picture (PiP) Floating Panes**: Tháo bất kỳ ô terminal hay log server thành cửa sổ nổi trong suốt trên cùng (Always-on-top) kèm snap 4 góc và chế độ click-through.
- **Zoomable Infinite Workspace Canvas**: Khung vẽ vô cực 2D cho phép lăn chuột thu nhỏ (zoom out) xem mạng lưới toàn bộ terminal worktree và phóng to (zoom in) tương tác chi tiết.
- **Zen Focus Mode & Backdrop Dimming**: Tự động hạ độ sáng và làm mờ (dimming & blur) các ô xung quanh để lập trình viên tập trung 100% vào ô code/terminal đang kích hoạt.

---

## 7. ⚡ Bảng Tra Cứu Toàn Bộ Phím Tắt & Lệnh OFA CLI

### 7.1. Bảng Phím Tắt Bàn Phím Đầy Đủ

| Thao tác | Linux / Windows | macOS | Mô tả |
| :--- | :--- | :--- | :--- |
| **Mở Tab mới** | `Ctrl + Shift + T` | `Cmd + T` | Khởi tạo 1 tab terminal mới |
| **Đóng Tab / Pane** | `Ctrl + Shift + W` | `Cmd + W` | Đóng tab hoặc ô chia đang active |
| **Chia đôi sang phải** | `Ctrl + Shift + D` | `Cmd + D` | Tách màn hình theo chiều dọc (Vertical Split) |
| **Chia đôi xuống dưới**| `Ctrl + Shift + E` | `Cmd + E` | Tách màn hình theo chiều ngang (Horizontal Split) |
| **Chuyển đổi Tab** | `Ctrl + Tab` | `Ctrl + Tab` | Lướt tuần tự qua các tab đang mở |
| **Gợi ý AI mờ** | `Tab` hoặc `→` | `Tab` hoặc `→` | Chấp nhận toàn bộ câu lệnh gợi ý Ghost-Text |
| **Nhập giọng nói** | `Ctrl + Shift + V` | `Cmd + Shift + V`| Kích hoạt ghi âm giọng nói giao việc cho Agent |
| **Sao chép văn bản** | `Ctrl + Shift + C` | `Cmd + C` | Sao chép vùng chọn trong terminal |
| **Dán văn bản** | `Ctrl + Shift + V` | `Cmd + V` | Dán văn bản vào terminal |
| **Mở Cẩm Nang** | Menu Help › Hướng dẫn | Menu Help › Hướng dẫn | Mở cửa sổ Hướng Dẫn Sử Dụng Native |
| **Xem Nhật ký Log** | `Ctrl + Shift + L` | `Cmd + Shift + L`| Mở cửa sổ theo dõi log chẩn đoán hệ thống |
| **Đóng Cửa Sổ** | `Escape` hoặc `Ctrl + W` | `Escape` hoặc `Cmd + W`| Đóng popover hoặc cửa sổ tra cứu |

### 7.2. Danh Sách Lệnh OFA CLI Hoàn Chỉnh

| Lệnh | Ý nghĩa & Tham số |
| :--- | :--- |
| `ofa remote open` | Khởi động dịch vụ điều khiển từ xa và hiển thị mã QR ghép đôi điện thoại |
| `ofa remote close` | Đóng dịch vụ điều khiển từ xa |
| `ofa assist "câu hỏi"` | Hỏi nhanh trợ lý AI về thông tin lỗi terminal hoặc giải thích mã nguồn |
| `ofa theme "Tên Theme"` | Thay đổi nhanh theme giao diện (ví dụ: `ofa theme "Kanagawa Wave"`) |
| `ofa skills` | Xem danh sách 313 kỹ năng gói sẵn và trạng thái bật/tắt |
| `ofa skills enable --category <nhóm>` | Bật toàn bộ kỹ năng thuộc nhóm (marketing, seo, dev,...) |
| `ofa lessons` | Liệt kê các kinh nghiệm, bài học đã lưu lại cho dự án hiện tại |
| `ofa docs` | Xuất dàn ý Markdown của repository kèm ước tính dung lượng token |
| `ofa company list` | Liệt kê các tổ chức / công ty đa agent đã cấu hình |
| `ofa company init <mẫu> --name <tên>` | Khởi tạo cấu hình công ty mới từ mẫu (dev, marketing,...) |
| `ofa sync open` | Mở cửa sổ đồng bộ hóa cấu hình qua đám mây |
| `ofa status` | Kiểm tra tình trạng kết nối tới Herdr daemon và số lượng agent |
| `ofa stop` | Dừng khẩn cấp toàn bộ các autopilot và agent đang chạy |

---

> 💡 **Mẹo**: Bạn có thể mở trực tiếp cửa sổ Hướng Dẫn Sử Dụng này ngay trong ứng dụng bất cứ lúc nào bằng cách click vào biểu tượng **Menu 3 dấu chấm (Hamburger)** ở góc trên thanh công cụ và chọn **"Hướng dẫn sử dụng"**!
