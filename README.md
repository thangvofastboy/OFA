<p align="center">
  <img src="assets/icons/herdr-ui-icon-badge.png" alt="Biểu tượng herdr-vgui" width="176" height="176">
</p>

<h1 align="center">herdr-vgui</h1>

<p align="center">
  <a href="https://github.com/thangvofastboy/herdr-vgui/actions/workflows/ci.yml"><img src="https://github.com/thangvofastboy/herdr-vgui/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

<p align="center">
  <a href="docs/cli.md">Dòng lệnh</a> ·
  <a href="crates/herdr-vgui/README.md">Phạm vi &amp; cấu hình giao diện</a> ·
  <a href="crates/herdr-vgui/PERFORMANCE.md">Báo cáo hiệu năng</a> ·
  <a href="AGENTS.md">Đóng góp</a>
</p>

Ứng dụng desktop gốc viết bằng Rust/GPUI cho macOS, Linux và Windows, làm giao
diện cho một daemon [Herdr](https://herdr.dev/) bạn tự cài. Ứng dụng tự vẽ các ô
terminal của daemon, kể cả khi chia ô, mà không chạy thêm trình giả lập terminal
nào hay bọc lại giao diện TUI.

Đây là bản fork của [penso/herdr-gpui](https://github.com/penso/herdr-gpui), với:

- **Tên mới:** `herdr-vgui` (crate, tệp thực thi, bundle identifier, tiêu đề cửa sổ, menu).
- **Giao diện tiếng Việt** và **hỗ trợ song ngữ Anh/Việt**: chọn trong
  **Cài đặt › Chung › Ngôn ngữ**, hoặc đặt `language = "vi"` / `language = "en"`
  trong tệp cấu hình. Mặc định là tiếng Việt.

> **Dự án không chính thức.** Không liên kết, không được bảo trợ hay hỗ trợ bởi
> Herdr hoặc [herdr.dev](https://herdr.dev/).

<p align="center">
  <img src="docs/screenshots/workspaces.png" alt="Cửa sổ ứng dụng: thanh bên với các không gian làm việc, worktree và agent; các tab trên thanh tiêu đề; ba ô chia chạy Neovim, git log và cargo test" width="900">
</p>

## Ngôn ngữ giao diện

Mọi nhãn trong mã nguồn được viết bằng tiếng Anh và tra bảng dịch lúc hiển thị,
nên đổi ngôn ngữ có hiệu lực ngay, không cần khởi động lại:

```toml
# ~/.config/herdr/config-gpui.local.toml (hoặc chọn trong Cài đặt)
language = "vi"   # "vi" = Tiếng Việt, "en" = English
```

Bảng dịch nằm ở `crates/herdr-vgui/src/i18n/vi/*.tsv`, mỗi dòng
`English<TAB>Tiếng Việt`. Nhãn nào chưa có bản dịch sẽ hiện bằng tiếng Anh.
Khi thêm nhãn mới, bọc nó bằng `tr("...")` (hoặc `trf("... {} ...", &[&x])`
khi có tham số) rồi chạy:

```sh
python3 scripts/check-i18n.py            # kiểm tra mọi nhãn đã có bản dịch
python3 scripts/check-i18n.py --missing  # in các nhãn còn thiếu dưới dạng TSV
```

## Cài đặt từ mã nguồn

Cần Rust/rustup (phiên bản ghim trong `rust-toolchain.toml`) và, trên macOS,
Xcode command-line tools. Trên Ubuntu 24.04 chạy trước
`bash scripts/install-linux-deps.sh` để cài thư viện X11/Wayland/phông chữ/ALSA.

```sh
git clone https://github.com/thangvofastboy/herdr-vgui.git
cd herdr-vgui
just run          # bản release tối ưu, có menu QA
just run-debug    # bản debug
just install      # cài tệp thực thi herdr-vgui vào ~/.cargo/bin
```

Không dùng `just`: `cargo run --locked --release -p herdr-vgui` hoặc
`cargo install --locked --force --path crates/herdr-vgui --bin herdr-vgui`.

Chạy `cargo test` hoặc `just ci` trên Unix cần thêm `python3` và `jq` trong PATH.

Trên Linux, phím tắt của ứng dụng dùng **Ctrl+Shift** (ví dụ Ctrl+Shift+T mở tab
mới, Ctrl+Shift+C/V để sao chép/dán). Xem
[phím tắt](crates/herdr-vgui/README.md#keyboard-shortcuts).

Windows vẫn ở mức thử nghiệm: CI kiểm tra build và test, nhưng cửa sổ gốc chưa
được kiểm thử thực tế. Xem [README của giao diện](crates/herdr-vgui/README.md#windows).

## Cách kết nối

```mermaid
flowchart LR
    subgraph app["herdr-vgui (repo này)"]
        ui["herdr-vgui<br/>cửa sổ, vẽ, nhập liệu"]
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

[Tab trình duyệt](crates/herdr-vgui/README.md#browser-tabs) là ngoại lệ: trang
web hiển thị cạnh terminal thuộc riêng về ứng dụng. Agent trong các ô mở chúng
bằng `herdr-vgui browser open URL`, thông qua một socket cục bộ riêng. Cũng
[dòng lệnh](docs/cli.md) đó điều khiển phần còn lại mà chỉ ứng dụng giữ: cửa sổ
và tab, ghi chú worktree, điểm khôi phục, cổng được chuyển tiếp và cài đặt.

## Giấy phép

Apache-2.0. Xem [LICENSE](LICENSE) và [NOTICE](NOTICE), cùng
[ghi công giao thức upstream](crates/herdr-protocol/NOTICE.md) cho các phần
được vendor của `herdr-protocol`. Mã gốc: © các tác giả của
[penso/herdr-gpui](https://github.com/penso/herdr-gpui).
