//! Dedicated native User Guide window with categorized feature tabs.

use crate::config::{Config, Theme, corners};
use crate::i18n::tr;
use gpui::{prelude::*, *};

actions!(user_guide_window, [Close]);

pub(crate) fn key_bindings() -> [KeyBinding; 2] {
    let close = if cfg!(target_os = "linux") {
        "ctrl-w"
    } else {
        "cmd-w"
    };
    [
        KeyBinding::new(close, Close, Some("UserGuideWindow")),
        KeyBinding::new("escape", Close, Some("UserGuideWindow")),
    ]
}

#[derive(Default)]
struct UserGuideWindowHandle(Option<WindowHandle<UserGuideWindow>>);
impl Global for UserGuideWindowHandle {}

#[derive(Clone, Default)]
struct Appearance {
    config: Config,
    theme: Theme,
}
impl Global for Appearance {}

pub(super) fn set_appearance(config: &Config, theme: &Theme, cx: &mut App) {
    cx.set_global(Appearance {
        config: config.clone(),
        theme: theme.clone(),
    });
}

pub(crate) fn open(cx: &mut App) {
    cx.defer(open_deferred);
}

fn open_deferred(cx: &mut App) {
    if let Some(handle) = cx.default_global::<UserGuideWindowHandle>().0
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let bounds = Bounds::centered(None, size(px(980.), px(680.)), cx);
    match cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(700.), px(480.))),
            titlebar: Some(crate::titlebar::options(tr("User Guide"))),
            app_owns_titlebar_drag: cfg!(target_os = "macos"),
            ..Default::default()
        },
        |window, cx| cx.new(|cx| UserGuideWindow::new(window, cx)),
    ) {
        Ok(handle) => cx.set_global(UserGuideWindowHandle(Some(handle))),
        Err(error) => tracing::error!("Could not open user guide window: {error}"),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum GuideTab {
    #[default]
    Overview,
    Themes,
    Terminal,
    Agents,
    Remote,
    Shortcuts,
}

pub(crate) struct UserGuideWindow {
    tab: GuideTab,
    focus: FocusHandle,
}

impl UserGuideWindow {
    fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        Self {
            tab: GuideTab::Overview,
            focus,
        }
    }

    fn select_tab(&mut self, tab: GuideTab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }
}

impl Render for UserGuideWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.default_global::<Appearance>().clone();
        let theme = appearance.theme;
        let config = appearance.config;
        let sidebar = self.render_sidebar(&theme, cx);
        let content = self.render_content(&theme);

        div()
            .key_context("UserGuideWindow")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, &Close, window, _| window.remove_window()))
            .size_full()
            .flex()
            .bg(rgb(theme.background))
            .text_color(rgb(theme.foreground))
            .font_family(config.terminal.family)
            .child(sidebar)
            .child(content)
    }
}

impl UserGuideWindow {
    fn render_sidebar(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let tabs = [
            (GuideTab::Overview, "🌟 Tổng quan", "Overview & Concept"),
            (
                GuideTab::Themes,
                "🎨 Giao diện & Theme",
                "Liquid Glass & Themes",
            ),
            (
                GuideTab::Terminal,
                "💻 Terminal & Workspace",
                "Panes, Ghost-Text, History",
            ),
            (
                GuideTab::Agents,
                "🤖 Trợ lý AI & Agents",
                "Diff Viewer & Pipelines",
            ),
            (
                GuideTab::Remote,
                "📱 Điều khiển từ xa",
                "Remote PWA & Quick Bar",
            ),
            (
                GuideTab::Shortcuts,
                "⚡ Phím tắt & CLI",
                "Shortcuts & Commands",
            ),
        ];

        let mut nav = div()
            .w(px(260.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(14.))
            .border_r_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface));

        nav = nav.child(
            div()
                .pb(px(12.))
                .border_b_1()
                .border_color(rgb(theme.active))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(16.))
                        .text_color(rgb(theme.primary()))
                        .child("OFA Cockpit"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(theme.muted))
                        .child("Cẩm nang hướng dẫn sử dụng"),
                ),
        );

        for (tab, title, subtitle) in tabs {
            let active = self.tab == tab;
            let item = div()
                .id(format!("guide-tab-{:?}", tab))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(corners::CONTROL))
                .cursor_pointer()
                .when(active, |el| {
                    el.bg(rgb(theme.active))
                        .border_l_2()
                        .border_color(rgb(theme.primary()))
                })
                .when(!active, |el| el.hover(|h| h.bg(rgb(theme.active))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_tab(tab, cx);
                }))
                .child(
                    div()
                        .font_weight(if active {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_size(px(13.))
                        .text_color(if active {
                            rgb(theme.primary())
                        } else {
                            rgb(theme.foreground)
                        })
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(theme.muted))
                        .child(subtitle),
                );
            nav = nav.child(item);
        }

        nav
    }

    fn render_content(&self, theme: &Theme) -> Stateful<Div> {
        let content = match self.tab {
            GuideTab::Overview => self.render_overview_page(theme),
            GuideTab::Themes => self.render_themes_page(theme),
            GuideTab::Terminal => self.render_terminal_page(theme),
            GuideTab::Agents => self.render_agents_page(theme),
            GuideTab::Remote => self.render_remote_page(theme),
            GuideTab::Shortcuts => self.render_shortcuts_page(theme),
        };

        div()
            .id("guide-content-scroll")
            .flex_1()
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(24.))
            .child(content)
    }

    fn render_overview_page(&self, theme: &Theme) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(heading("🌟 Giới Thiệu & Kiến Trúc OFA", theme))
            .child(paragraph(
                "OFA là Native AI-assisted Terminal & Multi-Agent Workspace Client được tối ưu bằng \
                GPUI engine siêu tốc trên Rust. OFA kết nối trực tiếp với daemon Herdr tại máy cục bộ.",
                theme,
            ))
            .child(card(
                "⚡ Điểm Khác Biệt Nổi Bật",
                vec![
                    "Tiến trình độc lập: Tắt ứng dụng giao diện thì Herdr daemon và terminal vẫn chạy ngầm.",
                    "Hiệu năng cực cao: GPUI vẽ trực tiếp qua GPU, phản hồi 120 FPS không độ trễ (< 5ms).",
                    "Đa không gian làm việc: Quản lý song song hàng chục repo, worktree git và terminal tabs.",
                    "AI Tích hợp sâu: Tự động phân tích lỗi, gợi ý lệnh mờ (ghost-text) và điều phối chuỗi Agent.",
                    "Song ngữ Anh - Việt: Đổi ngôn ngữ tức thì trong Cài đặt mà không cần khởi động lại.",
                ],
                theme,
            ))
            .child(card(
                "🔒 Local LLM (Ollama) & Lá Chắn Bảo Mật (Secret Shield)",
                vec![
                    "Hỗ trợ kết nối trực tiếp Ollama (qwen2.5-coder, llama3.3) chạy offline 100%, bảo mật tuyệt đối.",
                    "Lá chắn Secret Shield tự động che mờ [REDACTED_SECRET] khi phát hiện AWS, GitHub, OpenAI, Private Key.",
                ],
                theme,
            ))
            .child(card(
                "🚀 Bắt Đầu Nhanh",
                vec![
                    "Mở tab mới: Ctrl + Shift + T (hoặc Cmd + T)",
                    "Chia đôi màn hình: Ctrl + Shift + D (sang phải) hoặc Ctrl + Shift + E (xuống dưới)",
                    "Mở điều khiển từ xa: Chạy 'ofa remote open' trong terminal",
                    "Tra cứu kỹ năng Agent: Chạy 'ofa skills' trong terminal",
                ],
                theme,
            ))
    }

    fn render_themes_page(&self, theme: &Theme) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(heading("🎨 Giao Diện Kính Lỏng (Liquid Glass) & 6 Theme", theme))
            .child(paragraph(
                "OFA sở hữu ngôn ngữ thiết kế kính lỏng hiện đại với hệ số bo góc mềm mại, \
                hiệu ứng mờ nền desktop (backdrop blur) và hệ thống 6 theme thịnh hành.",
                theme,
            ))
            .child(card(
                "🌈 Danh Sách 6 Theme Mới",
                vec![
                    "Deep Ocean Glass: Xanh đại dương dạ quang, thiết kế riêng cho phong cách kính lỏng.",
                    "Kanagawa Wave: Nghệ thuật sóng biển Nhật Bản cổ điển, thanh lịch và êm mắt.",
                    "Vesper: Nền đen OLED tuyền tối giản với điểm nhấn vàng cam ấm cúng.",
                    "Material Oceanic: Chuẩn mực thiết kế Google Material Design cho lập trình viên.",
                    "Retro Synthwave 84: Phong cách neon cyberpunk hồng tím thập niên 80.",
                    "Retro Amber CRT: Màn hình bóng đèn phosphor màu hổ phách cổ điển.",
                ],
                theme,
            ))
            .child(card(
                "📋 Bộ Chuyển Nhanh Chế Độ Xem (1-Click Quick View)",
                vec![
                    "Nút chuyển nhanh đặt ngay cạnh ô tìm kiếm Không Gian ở thanh bên trái.",
                    "Comfortable: Danh sách chuẩn đầy đủ chi tiết nhánh git và trạng thái.",
                    "Orca: Dạng thẻ card bo góc nổi bật, hiển thị metadata host và PR.",
                    "Compact-rounded: Tinh gọn tối đa, tiết kiệm không gian trên màn hình nhỏ.",
                ],
                theme,
            ))
            .child(card(
                "🪟 Nền Mờ Desktop & Chế Độ Tập Trung (Zen Mode)",
                vec![
                    "Cấu hình opacity và blur trong tệp config để nhìn xuyên thấu nền desktop.",
                    "Zen Mode: Ẩn thanh tiêu đề và thanh bên để tập trung 100% vào dòng lệnh.",
                ],
                theme,
            ))
    }

    fn render_terminal_page(&self, theme: &Theme) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(heading("💻 Terminal & Không Gian Làm Việc", theme))
            .child(card(
                "💡 Gợi Ý Lệnh AI Mờ Thông Minh (Ghost-Text) & Truy Vấn (??)",
                vec![
                    "Tự động phát hiện loại dự án trong thư mục hiện hành (Git, Rust, Node, OFA).",
                    "Gợi ý lệnh tiếp theo mờ ngay trước con trỏ (git status, cargo test, pnpm dev,...).",
                    "Nhấn phím Tab hoặc Mũi tên phải (Right Arrow) để tự động chấp nhận toàn bộ lệnh.",
                    "Gõ '?? <câu hỏi>' hoặc 'how to: <câu hỏi>' để tự động dịch ngôn ngữ tự nhiên ra câu lệnh shell.",
                ],
                theme,
            ))
            .child(card(
                "⏱️ Tua Lại Lịch Sử Terminal & Bắt Lỗi Tự Động (Auto-Diagnosis)",
                vec![
                    "Bộ đệm vòng lưu trữ toàn bộ các khung hình terminal trong quá khứ.",
                    "Kéo thanh trượt dòng thời gian để xem lại log biên dịch, lỗi trước đó mà không ảnh hưởng tiến trình đang chạy.",
                    "Tự động bắt lỗi Rust compiler (E0308,...), Node.js, Python, Git conflict và tạo prompt sửa lỗi 1 chạm.",
                    "Micro-Checkpoints: Tự động lưu điểm phục hồi trước khi chạy lệnh nguy hiểm (rm -rf, git reset --hard).",
                ],
                theme,
            ))
            .child(card(
                "🌿 Git Worktree & Điểm Khôi Phục (Checkpoints)",
                vec![
                    "Tạo và chuyển đổi giữa các git worktree độc lập chỉ bằng 1 cú click.",
                    "Làm việc trên nhiều nhánh feature song song mà không cần git stash.",
                    "Checkpoints: Lưu và phục hồi toàn bộ bố cục tab, pane của phiên làm việc cũ.",
                ],
                theme,
            ))
            .child(card(
                "🌐 Tab Trình Duyệt Web Tích Hợp (Browser Tabs)",
                vec![
                    "Mở trang web hoặc app localhost ngay cạnh terminal: ofa browser open http://localhost:3000",
                    "Kiểm thử giao diện trực quan không cần rời khỏi màn hình ứng dụng.",
                ],
                theme,
            ))
    }

    fn render_agents_page(&self, theme: &Theme) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(heading("🤖 Trợ Lý AI & Điều Phối Agent (Orchestrator)", theme))
            .child(card(
                "🔍 Trình Duyệt Diff & Phê Duyệt Tương Tác (Interactive Diff Viewer)",
                vec![
                    "Hiển thị bảng so sánh trực quan các thay đổi code do Agent đề xuất.",
                    "Tô màu rõ ràng: Dòng thêm mới (xanh lá) và Dòng xóa bỏ (đỏ).",
                    "Thao tác 1 click: Bấm 'Approve' để áp dụng ngay vào tệp, hoặc 'Reject' để từ chối.",
                ],
                theme,
            ))
            .child(card(
                "⛓️ Chuỗi Quy Trình Tự Động & Phản Biện Chéo (Peer Review)",
                vec![
                    "Định nghĩa pipeline liên hoàn: Plan ➔ Code ➔ Review ➔ Test ➔ Notify.",
                    "Tự động chuyển giao kết quả và artifact giữa các bước thực thi.",
                    "Chế độ Agent Peer Review: Agent QA/Security tự động phản biện chéo code của Agent Coder trước khi merge.",
                ],
                theme,
            ))
            .child(card(
                "🏢 Phòng Điều Hành Tác Chiến (Live War Room) & Kanban",
                vec![
                    "War Room Dashboard: Giám sát đa Agent song song trên các worktree kèm chỉ số CPU/RAM và log thời gian thực.",
                    "Đồng bộ Issue & PR từ GitHub, GitLab, Beads, Linear và Jira với 6 làn Kanban trực quan.",
                ],
                theme,
            ))
            .child(card(
                "🏢 Tổ Chức Công Ty Đa Agent & Autopilot An Toàn",
                vec![
                    "Cấu hình công ty: Phân vai, trần chi tiêu (spend_cap_usd), chuyển giao ([[handoffs]]).",
                    "Autopilot với 3 mức quyền: auto (tự động), confirm (xác nhận), deny (chặn đứng).",
                    "Cổng chất lượng: checks, e2e, code_review đảm bảo tiêu chuẩn code trước khi merge.",
                    "Kho 313 skills gói sẵn, lệnh bài học 'ofa lessons' và dàn ý 'ofa docs' tiết kiệm token.",
                ],
                theme,
            ))
            .child(card(
                "🎙️ Nhập Lệnh Bằng Giọng Nói (Voice Input)",
                vec![
                    "Nhấn giữ phím tắt Ctrl + Shift + V để ra lệnh cho Agent bằng giọng nói.",
                    "Hỗ trợ cả tiếng Việt và tiếng Anh, tự động chuyển thành văn bản tức thì.",
                ],
                theme,
            ))
    }

    fn render_remote_page(&self, theme: &Theme) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(heading("📱 Điều Khiển Từ Xa & Mạng Thiết Bị", theme))
            .child(card(
                "🔗 Kết Nối Dễ Dàng Qua QR",
                vec![
                    "Chạy lệnh 'ofa remote open' trên máy tính để lấy mã QR và dãy 6 chữ số.",
                    "Mở camera điện thoại quét mã QR hoặc truy cập địa chỉ IP mạng nội bộ / Tailscale.",
                    "Chọn 'Thêm vào Màn hình chính' trên điện thoại để dùng như ứng dụng Native.",
                ],
                theme,
            ))
            .child(card(
                "⌨️ Dải Phím Lập Trình Viên Di Động (Mobile Quick Bar)",
                vec![
                    "Thanh phím nổi phía trên bàn phím ảo: ESC, Ctrl+C, Tab, |, ~, /, -, ↑, ↓.",
                    "Phím tắt 1 chạm các lệnh: git status, cargo test, pnpm dev, clear.",
                    "Rung phản hồi xúc giác nhẹ (Haptics) mỗi khi chạm.",
                ],
                theme,
            ))
            .child(card(
                "🔒 Bảo Mật Sinh Trắc Học & Khóa PIN (App Lock)",
                vec![
                    "Bảo vệ màn hình terminal bằng Face ID, Touch ID hoặc mã PIN 4 chữ số.",
                    "Chạm nút ổ khóa trên header để khóa nhanh khi rời khỏi máy.",
                ],
                theme,
            ))
            .child(card(
                "🔔 Cảnh Báo Chuông Terminal & Thông Báo Đẩy",
                vec![
                    "Tự động phát rung và gửi Web Push Notification khi terminal gặp Bell hoặc khi Agent xong task.",
                ],
                theme,
            ))
            .child(card(
                "🚀 Dò Tìm Thiết Bị (Discovery) & Dịch Chuyển (Teleport)",
                vec![
                    "Tự động dò tìm các daemon Herdr trong mạng LAN (mDNS) và SSH hosts.",
                    "Teleport: Dịch chuyển toàn bộ không gian làm việc sang máy khác không gián đoạn.",
                    "Đồng bộ cấu hình qua đám mây với 'ofa sync open' (tự động sao lưu .bak).",
                ],
                theme,
            ))
    }

    fn render_shortcuts_page(&self, theme: &Theme) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(heading("⚡ Bảng Tra Cứu Phím Tắt & Lệnh CLI", theme))
            .child(card(
                "⌨️ Phím Tắt Bàn Phím Phổ Biến",
                vec![
                    "Ctrl + Shift + T / Cmd + T : Mở tab terminal mới",
                    "Ctrl + Shift + W / Cmd + W : Đóng tab / pane hiện tại",
                    "Ctrl + Shift + D / Cmd + D : Chia đôi màn hình sang phải",
                    "Ctrl + Shift + E / Cmd + E : Chia đôi màn hình xuống dưới",
                    "Ctrl + Shift + V          : Ghi âm giọng nói giao việc cho Agent",
                    "Tab / Right Arrow         : Chấp nhận gợi ý lệnh AI mờ (Ghost-Text)",
                    "Ctrl + Tab                : Chuyển đổi qua lại giữa các tab",
                    "Ctrl + Shift + L          : Mở cửa sổ nhật ký chẩn đoán hệ thống (Logs)",
                    "Escape                    : Đóng popover / cửa sổ tra cứu",
                ],
                theme,
            ))
            .child(card(
                "🛠️ Tiện Ích Lập Trình Viên (Clipboard, Ports, Scratchpad, Sound)",
                vec![
                    "Quản lý Clipboard & Bookmark: Tự động lưu lịch sử copy, ghim (bookmark) các đoạn quan trọng, cấu hình dung lượng lưu và dọn dẹp các mục không bookmark chỉ với 1 chạm.",
                    "Quản lý Listening Ports: Tự động phân loại cổng web (3000, 5173, 8080) và tạo lệnh curl health check.",
                    "Sổ tay Scratchpad: Lưu trữ snippet lệnh, query SQL tái sử dụng nhanh chóng.",
                    "Âm thanh cơ học & chuông báo: Âm gõ phím cơ học thocky và chuông báo hoàn thành nhiệm vụ.",
                ],
                theme,
            ))
            .child(card(
                "🚀 Bộ 5 Siêu Tính Năng Đột Phá (Next-Gen Superpowers)",
                vec![
                    "Visual Git Graph Canvas: Cây DAG commit 120 FPS kéo thả rebase, squash và tạo script git-rebase-todo.",
                    "Live Agent Ghost Cursor: Con trỏ ảo hiển thị vị trí Agent đang gõ code và cảnh báo xung đột dòng sửa đổi.",
                    "Instant Devcontainer Sandbox: Tự động spawn Docker container cô lập cho từng worktree agent chạy độc lập.",
                    "Semantic Context Compressor: Lọc nhiễu terminal log, trích xuất lỗi cốt lõi, tiết kiệm 70-80% token LLM.",
                    "Agent Voice Debrief: Tự động tổng hợp báo cáo kết quả công việc qua giọng nói rảnh tay (SSML prosody).",
                ],
                theme,
            ))
            .child(card(
                "🎨 Đỉnh Cao Giao Diện Tương Tác (Next-Gen UI/UX)",
                vec![
                    "HUD Mini-Map Radar: Thanh radar GPU cuộn dọc ánh xạ lỗi/cảnh báo, click dịch chuyển tức thời.",
                    "Cyberpunk Radial Wheel: Bánh xe thao tác 8 hướng mở quanh con trỏ chuột cho phép vẩy chuột siêu tốc.",
                    "Aurora Ambient Glow: Viền phát sáng cực quang sinh động báo trạng thái Agent thở/thành công/lỗi.",
                    "PiP Floating Panes: Tháo ô terminal thành cửa sổ nổi trong suốt trên cùng (Always-on-Top).",
                    "Infinite Canvas 2D: Khung vẽ vô cực phóng to / thu nhỏ tương tác mạng lưới đa worktree.",
                    "Zen Focus Mode: Tự động làm mờ và giảm độ sáng xung quanh, tập trung cao độ vào ô active.",
                ],
                theme,
            ))
            .child(card(
                "💻 Các Lệnh Điều Khiển 'ofa' CLI",
                vec![
                    "ofa remote open          : Mở dịch vụ điều khiển từ xa qua điện thoại",
                    "ofa remote close         : Đóng kết nối điều khiển từ xa",
                    "ofa skills               : Quản lý kho 313 kỹ năng chuyên sâu của Agent",
                    "ofa lessons              : Quản lý bài học và ngữ cảnh dự án đã ghi nhớ",
                    "ofa docs                 : Xuất dàn ý tài liệu Markdown để tiết kiệm token",
                    "ofa company list         : Xem danh sách tổ chức / công ty đa agent",
                    "ofa sync open            : Mở hộp thoại đồng bộ cấu hình qua đám mây",
                    "ofa assist 'câu hỏi'     : Hỏi nhanh trợ lý AI về lỗi terminal",
                    "ofa theme 'Tên Theme'    : Đổi nhanh theme giao diện",
                    "ofa status               : Xem trạng thái daemon và số lượng agent",
                    "ofa stop                 : Dừng khẩn cấp toàn bộ các autopilot",
                ],
                theme,
            ))
    }
}

fn heading(text: &str, theme: &Theme) -> Div {
    div()
        .font_weight(FontWeight::BOLD)
        .text_size(px(18.))
        .text_color(rgb(theme.primary()))
        .child(text.to_string())
}

fn paragraph(text: &str, theme: &Theme) -> Div {
    div()
        .text_size(px(13.))
        .text_color(rgb(theme.foreground))
        .line_height(px(20.))
        .child(text.to_string())
}

fn card(title: &str, items: Vec<&str>, theme: &Theme) -> Div {
    let mut c = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(14.))
        .rounded(px(corners::PANEL))
        .bg(rgb(theme.surface))
        .border_1()
        .border_color(rgb(theme.active));

    c = c.child(
        div()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(14.))
            .text_color(rgb(theme.primary()))
            .child(title.to_string()),
    );

    for item in items {
        c = c.child(
            div()
                .flex()
                .gap(px(8.))
                .text_size(px(13.))
                .text_color(rgb(theme.foreground))
                .child(div().text_color(rgb(theme.muted)).child("•"))
                .child(div().child(item.to_string())),
        );
    }

    c
}

#[cfg(test)]
mod tests;
