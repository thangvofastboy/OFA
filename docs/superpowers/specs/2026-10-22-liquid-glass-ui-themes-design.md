# Giao diện Kính Lỏng (Liquid Glass) & Bộ Theme Mới (Desktop App & PWA): Thiết kế

Ngày: 2026-10-22  
Trạng thái: Đã cập nhật đầy đủ tùy chọn chế độ xem nhanh (List / Card / Compact) theo yêu cầu người dùng.

## Mục đích (Intent)

Người dùng muốn nâng cấp giao diện của OFA (cả Desktop Native App lẫn Remote PWA trên điện thoại) trở nên đẹp mắt, hiện đại và sống động hơn theo phong cách **Kính lỏng Dark Mode (Liquid Glassmorphism)**, bo tròn mềm mại các góc, căn chỉnh khoảng cách các phần tử thoáng đãng, bổ sung các animation phản hồi thị giác, tích hợp bộ theme thịnh hành (Trending) và theme Retro cổ điển.
Đặc biệt, bổ sung **bộ chuyển đổi chế độ xem nhanh (Quick View Switcher: List / Card / Compact)** ngay trên thanh điều khiển của panel bên trái để thao tác tiện lợi và tức thì.

## Mục tiêu (Goals)

1. **Bộ Theme Đa Dạng (6 Theme mới)**:
   - Cung cấp 6 theme mới cho cả Desktop App và Mobile PWA:
     - `Deep Ocean Glass`: Kính lỏng đại dương xanh ngọc sâu thẳm.
     - `Kanagawa Wave`: Sắc thái mực Sumi-e truyền thống Nhật Bản, êm dịu, trending.
     - `Vesper`: Tối giản đen tuyền sang trọng với ánh hổ phách ấm cúng.
     - `Material Oceanic`: Chuẩn Material Teal kinh điển, độ tương phản cao.
     - `Retro Synthwave 84`: Neon retro 80s hồng/tím/cyan rực rỡ.
     - `Retro Amber CRT`: Màn hình đèn huỳnh quang hổ phách cổ điển.
2. **Nâng cấp độ bo góc & độ thoáng Desktop Native UI**:
   - Tăng các bán kính bo góc chuẩn trong `corners` (`PANEL`: 16px, `CONTROL`: 10px, `SMALL`: 6px).
   - Tối ưu khoảng cách nội dung (padding terminal 12px x 10px, sidebar gap 8px, row padding 5px).
   - Kích hoạt hiệu ứng kính mờ `[backdrop]` (`opacity = 0.85`, `blur = true`).
3. **Bộ chuyển đổi chế độ xem nhanh trên Sidebar (Quick View Switcher)**:
   - Thêm nút chuyển đổi chế độ hiển thị Spaces & Agents ngay trên thanh tiêu đề Sidebar:
     - 📋 **List View** (`comfortable-rounded`): Hiển thị cây thư mục chi tiết, nhánh git, PR.
     - 🗂️ **Card / Grid View** (`orca`): Thẻ card độc lập bo góc mềm với badge trạng thái.
     - 📑 **Compact View** (`compact-rounded`): 1 dòng siêu gọn cho phép quan sát số lượng lớn workspaces/agents.
   - Thao tác 1-click chuyển đổi tức thì trên giao diện và lưu vào cấu hình.
4. **Hiệu ứng Animation Động trên Desktop**:
   - Thêm hiệu ứng hover sáng nhẹ trên các tab và nút bấm.
   - Hiệu ứng viền phát sáng nhịp thở (breathing glow pulse) trên tab đang kích hoạt (active tab).
5. **Tái thiết kế Giao diện PWA (Mobile Remote)**:
   - Thanh điều hướng nổi dạng viên thuốc (**Floating Pill Dock**) với `backdrop-filter: blur(20px)`.
   - Các card thông tin, dashboard tiles và terminal container dạng **Floating Glass Cards** bo góc 16px viền kính mỏng.
   - Thêm vi chuyển động (micro-interactions): nhịp thở trên chấm trạng thái live, phản hồi xúc giác rung (Haptic feedback) khi chạm các nút thao tác.
   - Tích hợp bộ chọn theme mới vào PWA với hỗ trợ đầy đủ song ngữ Việt / Anh.

## Giới hạn & Ràng buộc (Constraints)

- Giữ vững quy tắc **File size limit 1,000 dòng** theo `AGENTS.md`. Không file nào vượt quá giới hạn.
- Mọi theme mới trong `Theme::BUILTIN_NAMES` phải có màu nền (`background`) độc nhất và tên ASCII hợp lệ, vượt qua các unit test trong `crates/ofa/src/config/tests/`.
- Danh sách `Theme::BUILTIN_NAMES` giữ đúng thứ tự.
- Animation trong GPUI chạy trên GPU, không thực hiện tính toán nặng hay I/O trên UI thread.
- Giao diện PWA phục vụ qua CSP nghiêm ngặt: không thêm thư viện ngoài, chỉ dùng CSS vanilla và JS chuẩn tối ưu hiệu năng.
