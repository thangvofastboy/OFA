<p align="center">
  <img src="assets/icons/herdr-ui-icon-badge.png" alt="Biểu tượng OFA" width="176" height="176">
</p>

<h1 align="center">OFA</h1>

<p align="center">
  <b>Giao diện desktop gốc cho Herdr — kèm bàn điều phối nhiều agent AI.</b>
</p>

<p align="center">
  <a href="https://github.com/thangvofastboy/OFA/actions/workflows/ci.yml"><img src="https://github.com/thangvofastboy/OFA/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/Rust-GPUI-dea584?logo=rust&logoColor=white" alt="Rust + GPUI">
  <img src="https://img.shields.io/badge/macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-6c63ff" alt="Nền tảng">
  <img src="https://img.shields.io/badge/giao%20di%E1%BB%87n-Ti%E1%BA%BFng%20Vi%E1%BB%87t%20%2F%20English-22c55e" alt="Ngôn ngữ">
  <img src="https://img.shields.io/badge/skills-313-f59e0b" alt="313 skill">
  <img src="https://img.shields.io/badge/license-Apache--2.0-0ea5e9" alt="Apache-2.0">
</p>

<p align="center">
  <a href="docs/cli.md">Dòng lệnh</a> ·
  <a href="docs/orchestrator.md">Bàn điều phối</a> ·
  <a href="docs/multi-agent.md">Nhiều agent</a> ·
  <a href="docs/remote.md">Điều khiển từ điện thoại</a> ·
  <a href="docs/config-sync.md">Đồng bộ cấu hình</a> ·
  <a href="crates/ofa/README.md">Giao diện</a> ·
  <a href="crates/ofa/PERFORMANCE.md">Hiệu năng</a> ·
  <a href="AGENTS.md">Đóng góp</a>
</p>

Ứng dụng desktop gốc viết bằng Rust/GPUI cho macOS, Linux và Windows, làm giao
diện cho một daemon [Herdr](https://herdr.dev/) bạn tự cài. Ứng dụng tự vẽ các ô
terminal của daemon, kể cả khi chia ô, mà không chạy thêm trình giả lập terminal
nào hay bọc lại giao diện TUI.

Đây là bản fork của [penso/herdr-gpui](https://github.com/penso/herdr-gpui), với:

- **Tên mới:** OFA (tiêu đề cửa sổ, menu, About); crate và tệp thực thi `ofa`, bundle identifier `io.github.thangvofastboy.ofa`.
- **Giao diện tiếng Việt** và **hỗ trợ song ngữ Anh/Việt**: chọn trong
  **Cài đặt › Chung › Ngôn ngữ**, hoặc đặt `language = "vi"` / `language = "en"`
  trong tệp cấu hình. Mặc định là tiếng Việt.

> **Dự án không chính thức.** Không liên kết, không được bảo trợ hay hỗ trợ bởi
> Herdr hoặc [herdr.dev](https://herdr.dev/).

<p align="center">
  <img src="docs/screenshots/workspaces.png" alt="Cửa sổ ứng dụng: thanh bên với các không gian làm việc, worktree và agent; các tab trên thanh tiêu đề; ba ô chia chạy Neovim, git log và cargo test" width="900">
</p>

## ✨ Điểm nổi bật

| | Tính năng | Mô tả |
| --- | --- | --- |
| 🖥️ | **Terminal gốc** | Vẽ trực tiếp các ô terminal của daemon Herdr, kể cả chia ô; không thêm trình giả lập hay bọc TUI. |
| 🧭 | **Bàn điều phối** | Hàng đợi việc từ GitHub, GitLab, Beads, Linear và Jira (Linear và Jira chỉ đọc), tab Bảng, mục chưa đọc, giao việc cho agent. Xem [docs/orchestrator.md](docs/orchestrator.md). |
| 🤖 | **Nhiều agent & autopilot** | Vai trò, agent, chuyển giao (`[[handoffs]]`), trần chi tiêu theo thành viên (`spend_cap_usd`) và chính sách cấp quyền. Xem [docs/multi-agent.md](docs/multi-agent.md). |
| 🚦 | **Cổng kiểm tra** | Cổng `checks`, `e2e` và `code_review` chặn việc chưa đạt trước khi hoàn tất. |
| 🧰 | **Thư viện 313 skill** | 18 nhóm (kinh doanh, SEO, thiết kế…), bật/tắt từng skill hoặc cả nhóm, có tìm kiếm; kèm lệnh `/redteam`, `/premortem`, `/tripwire`. |
| 🧠 | **Bài học & dàn ý tài liệu** | `ofa lessons` giữ ngữ cảnh giữa các phiên; `ofa docs` cho agent đọc dàn ý thay vì cả tài liệu để tiết kiệm token. |
| 📱 | **Điều khiển từ điện thoại** | PWA gọn nhẹ: duyệt hàng đợi, xem agent, dừng việc; giao diện sáng/tối, Việt/Anh. Xem [docs/remote.md](docs/remote.md). |
| ☁️ | **Đồng bộ công ty** | Đẩy/kéo tệp cấu hình công ty qua Supabase, chạy thủ công, có kiểm tra và bản sao `.bak`. Xem [docs/config-sync.md](docs/config-sync.md). |
| 🌏 | **Song ngữ** | Tiếng Việt và English, đổi tức thì không cần khởi động lại. |

> Tab Skills và các chế độ điều phối cần gắn vào một daemon Herdr đang chạy.
> Giao diện gốc chưa được kiểm tra bằng mắt trên máy có màn hình trong repo này.

## 🔀 Luồng làm việc nhiều agent

```mermaid
flowchart LR
    src["GitHub · GitLab · Beads<br/>Linear · Jira"] --> queue["Hàng đợi<br/>việc"]
    queue --> plan["Autopilot<br/>lập kế hoạch"]
    plan --> policy{"Chính sách<br/>& trần chi tiêu"}
    policy -->|cho phép| agent["Agent trong<br/>ô terminal"]
    policy -->|cần duyệt| you["Bạn duyệt<br/>(máy hoặc điện thoại)"]
    you --> agent
    agent --> gates["Cổng: checks<br/>e2e · review"]
    gates -->|đạt| done["Hoàn tất<br/>+ bài học"]
    gates -->|chưa đạt| handoff["Chuyển giao<br/>cho agent khác"]
    handoff --> agent
```

## 🚀 Bắt đầu nhanh

```sh
ofa skills                      # skill gói sẵn và trạng thái bật/tắt
ofa skills enable --category marketing   # id nhóm: xem docs/cli.md
ofa lessons                     # bài học đã lưu cho dự án
ofa docs                        # dàn ý Markdown của repo, kèm cỡ token
ofa remote open                 # mở cửa sổ ghép đôi điện thoại
ofa sync open                   # cửa sổ đồng bộ; bạn xác nhận từng lần
```

Danh sách đầy đủ và mã thoát: [docs/cli.md](docs/cli.md).

## 🌏 Ngôn ngữ giao diện

Mọi nhãn trong mã nguồn được viết bằng tiếng Anh và tra bảng dịch lúc hiển thị,
nên đổi ngôn ngữ có hiệu lực ngay, không cần khởi động lại:

```toml
# ~/.config/herdr/config-gpui.local.toml (hoặc chọn trong Cài đặt)
language = "vi"   # "vi" = Tiếng Việt, "en" = English
```

Bảng dịch nằm ở `crates/ofa/src/i18n/vi/*.tsv`, mỗi dòng
`English<TAB>Tiếng Việt`. Nhãn nào chưa có bản dịch sẽ hiện bằng tiếng Anh.
Khi thêm nhãn mới, bọc nó bằng `tr("...")` (hoặc `trf("... {} ...", &[&x])`
khi có tham số) rồi chạy:

```sh
python3 scripts/check-i18n.py            # kiểm tra mọi nhãn đã có bản dịch
python3 scripts/check-i18n.py --missing  # in các nhãn còn thiếu dưới dạng TSV
```

## 🛠️ Cài đặt từ mã nguồn

Cần Rust/rustup (phiên bản ghim trong `rust-toolchain.toml`) và, trên macOS,
Xcode command-line tools. Trên Ubuntu 24.04 chạy trước
`bash scripts/install-linux-deps.sh` để cài thư viện X11/Wayland/phông chữ/ALSA.

```sh
git clone https://github.com/thangvofastboy/OFA.git
cd OFA
just run          # bản release tối ưu, có menu QA
just run-debug    # bản debug
just install      # cài tệp thực thi OFA vào ~/.cargo/bin
```

Không dùng `just`: `cargo run --locked --release -p ofa` hoặc
`cargo install --locked --force --path crates/ofa --bin ofa`.

Chạy `cargo test` hoặc `just ci` trên Unix cần thêm `python3` và `jq` trong PATH.

Trên Linux, phím tắt của ứng dụng dùng **Ctrl+Shift** (ví dụ Ctrl+Shift+T mở tab
mới, Ctrl+Shift+C/V để sao chép/dán). Xem
[phím tắt](crates/ofa/README.md#keyboard-shortcuts).

Windows vẫn ở mức thử nghiệm: CI kiểm tra build và test, nhưng cửa sổ gốc chưa
được kiểm thử thực tế. Xem [README của giao diện](crates/ofa/README.md#windows).

## 🔌 Cách kết nối

```mermaid
flowchart LR
    subgraph app["OFA (repo này)"]
        ui["OFA<br/>cửa sổ, vẽ, nhập liệu"]
        client["herdr-client<br/>dò tìm, socket, phiên"]
        proto["herdr-protocol<br/>đóng khung, bản vá bề mặt"]
        ui --> client --> proto
    end

    proto <-->|"khung bincode qua<br/>herdr-client.sock"| daemon

    subgraph host["Máy của bạn hoặc máy chủ SSH đã lưu"]
        daemon["herdr daemon"]
        daemon --> terms["tiến trình terminal,<br/>không gian làm việc, agent"]
    end
```

Daemon sở hữu các terminal và toàn bộ trạng thái phiên. Ứng dụng gắn vào socket
**client** nhị phân, vẽ các bề mặt được gửi tới và gửi lại thao tác nhập. Đóng
hay tách ứng dụng vẫn giữ daemon và các terminal chạy tiếp.

[Tab trình duyệt](crates/ofa/README.md#browser-tabs) là ngoại lệ: trang
web hiển thị cạnh terminal thuộc riêng về ứng dụng. Agent trong các ô mở chúng
bằng `ofa browser open URL`, thông qua một socket cục bộ riêng. Cũng
[dòng lệnh](docs/cli.md) đó điều khiển phần còn lại mà chỉ ứng dụng giữ: cửa sổ
và tab, ghi chú worktree, điểm khôi phục, cổng được chuyển tiếp và cài đặt.

## 📄 Giấy phép

Apache-2.0. Xem [LICENSE](LICENSE) và [NOTICE](NOTICE), cùng
[ghi công giao thức upstream](crates/herdr-protocol/NOTICE.md) cho các phần
được vendor của `herdr-protocol`. Mã gốc: © các tác giả của
[penso/herdr-gpui](https://github.com/penso/herdr-gpui).
