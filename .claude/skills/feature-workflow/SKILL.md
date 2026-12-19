---
name: feature-workflow
description: "Mandatory workflow for every feature request in OFA: detailed plan, advisor review loop, phase split by a strong model, user confirmation before subagents, model and effort chosen per task by difficulty and criticality, each task reviewed by a stronger model at most 3 rounds. Trigger: làm tính năng mới, thêm tính năng, yêu cầu feature, làm feature, implement tính năng, lên plan làm tính năng."
---

# feature-workflow: từ yêu cầu tính năng tới code đã review

Mọi yêu cầu làm tính năng đi qua 7 bước dưới đây theo đúng thứ tự. Không viết code trước bước 5.
Bug fix một dòng hay câu hỏi tra cứu không phải yêu cầu tính năng và không dùng skill này.

## Đường tắt cho việc nhỏ

Yêu cầu đi đường tắt khi đủ cả ba điều kiện: sửa tối đa 2 file code, không có task nghiêm trọng theo
định nghĩa ở bước 3, không đổi format file cấu hình hay schema dữ liệu lưu trên đĩa. Đường tắt vẫn viết
plan (một phase, nửa trang) nhưng bỏ advisor ở bước 2, bỏ bước 4 (session chính tự làm), review ở bước 6
chỉ một người review, vẫn tối đa 3 vòng. Ghi `Path: fast` trong plan. Không chắc có đủ điều kiện thì đi
đường đầy đủ.

Trong lúc làm mà phát hiện việc vượt điều kiện thì dừng, đổi `Path: full` và quay lại bước 2.

## Ba công cụ và cách thay khi vắng

`advisor` là tool của session, không phải lúc nào cũng có. Có thì gọi `advisor()` (không tham số, nó đọc
toàn bộ transcript). Không có thì spawn `Agent` với `model: opus`, `effort: high`, prompt chỉ trỏ tới file
plan và diff, yêu cầu trả danh sách vấn đề xếp theo mức nghiêm trọng, không sửa file.

Agent tool nhận `opus`, `sonnet`, `haiku`, không nhận số phiên bản. Session chính không tự đổi model được:
khi bước cần model mạnh mà session đang chạy model khác, đề nghị user gõ `/model opus` hoặc `/effort high`,
hoặc giao bước đó cho agent `Plan` với `model: opus`.

Hỏi user luôn bằng `AskUserQuestion`, mỗi câu tự đứng được vì user có thể chỉ thấy hộp thoại.

## Bước 1: plan chi tiết

Đọc code liên quan trước khi viết plan. Dùng grep và Read, hoặc agent `Explore` nếu việc tra cứu rộng.
Làm rõ yêu cầu bằng cách hỏi từng câu một, mỗi câu kèm phương án đề xuất; câu nào trả lời được bằng code
thì đọc code thay vì hỏi. Dừng hỏi khi mọi nhánh quyết định đã có câu trả lời.

Viết plan vào `docs/plans/<yyyy-mm-dd>-<slug>.md` nếu repo có thư mục đó, không thì vào `docs/` hoặc chỗ
user chỉ định. File này là nguồn sự thật cho mọi bước sau và là thứ agent con đọc, nên phải đủ để một người
chưa đọc hội thoại làm được. Các mục:

Mục tiêu và phạm vi: làm gì, không làm gì, ai dùng. Hành vi mong đợi viết thành ví dụ input và output cụ
thể. Các file, crate, module, hàm bị chạm, kèm đường dẫn. Rủi ro: tương thích ngược với dữ liệu người
dùng đã lưu, hiệu năng, nền tảng (Linux, macOS, Windows), giao diện. Cách kiểm thử: test nào, gate nào, cách
thử tay. Câu hỏi còn mở, mỗi câu kèm phương án mặc định.

## Bước 2: advisor review plan, sửa tới khi đạt

Gọi advisor (hoặc agent thay thế) review plan. Mỗi vấn đề advisor nêu thì sửa plan hoặc ghi lý do không sửa
vào mục câu hỏi mở. Gọi lại advisor sau mỗi lần sửa.

Tối đa 3 vòng. Vòng 3 vẫn còn vấn đề chặn thì dừng, báo user danh sách vấn đề và hỏi hướng đi bằng
`AskUserQuestion`. Không mở vòng 4.

Plan đạt khi advisor không còn nêu vấn đề chặn. Ghi dòng `Status: plan reviewed <ngày>` vào đầu file.

## Bước 3: model mạnh chia phase và task

Bước này chạy trên opus (session chính đang là opus, hoặc agent `Plan` với `model: opus`, `effort: high`,
prompt trỏ tới file plan). Kết quả ghi vào cùng file plan, mục `## Phases`.

Mỗi phase kết thúc ở trạng thái build được và test xanh, có thể merge riêng. Thứ tự theo phụ thuộc: kiểu dữ
liệu và format file trước, logic sau, giao diện cuối.

Mỗi task trong phase ghi đủ: id (`P1.T2`), file sẽ đổi, việc phải làm, tiêu chí xong kiểm được bằng lệnh
(test nào xanh, grep nào ra rỗng), độ khó, mức nghiêm trọng, model và effort cho người làm, model cho người
review. Hai task không cùng sửa một file thì ghi là chạy song song được.

### Độ khó, mức nghiêm trọng, và model

Task là nghiêm trọng khi chạm dữ liệu người dùng lưu trên đĩa (định dạng, migration, xoá), quyền hệ thống
(đọc file ngoài workspace, mạng, clipboard, quyền shell), tiến trình nền hoặc IPC, hoặc có nhiều caller dùng
chung. Còn lại là thường.

| Task | Người làm | Người review |
|---|---|---|
| Tra cứu, liệt kê, đếm | `haiku`, effort `low` | không cần review |
| Code theo pattern có sẵn, test, docs | `sonnet`, effort `medium` | `opus`, effort `medium` |
| Logic mới, nhiều file, debug khó | `opus`, effort `medium` | `opus`, effort `high` |
| Nghiêm trọng, bất kể độ khó | `opus`, effort `high` | `opus`, effort `high`, cộng advisor |

Người review luôn mạnh hơn hoặc ngang người làm, không bao giờ yếu hơn.

## Bước 4: hỏi user có chạy subagent không

Trình bày bảng task của bước 3 và hỏi bằng `AskUserQuestion` với ba lựa chọn: chạy bằng subagent theo bảng;
session chính tự làm tuần tự (ít token hơn khi task nhỏ, mất song song); chỉnh bảng trước. Không spawn agent
làm code khi user chưa chọn.

## Bước 5: thực thi

Làm theo phase, xong phase này mới sang phase sau. Task song song được thì spawn cùng một lượt.

Prompt cho agent con ngắn và trỏ tới file: đường dẫn plan, id task, nhánh, lệnh kiểm tra tiêu chí xong.
Không dán nội dung file vào prompt. Ghi rõ agent không commit.

Task nghiêm trọng viết test trước: test đỏ cho hành vi trong plan, rồi code cho xanh.

Mọi agent chạy chung working tree. Hai task phải sửa cùng một file thì chạy tuần tự, không song song.
Trước khi giao task, ghi `Base: <sha>` (`git rev-parse HEAD`) cạnh id task trong plan. Diff của task là
`git diff <sha> -- <file của task>`.

Repo có thay đổi chưa commit của người khác thì không tự gộp hay commit chúng. Chỉ đụng file của task.

## Bước 6: review từng task, tối đa 3 vòng

Mỗi task xong thì người review theo bảng bước 3 đọc diff của task và plan. Review trả danh sách vấn đề, mỗi
vấn đề có file, dòng, kịch bản lỗi cụ thể, mức nghiêm trọng. Agent làm task nhận danh sách qua `SendMessage`
(giữ được ngữ cảnh), sửa, chạy lại tiêu chí xong, báo lại. Người review chỉ đọc phần vừa sửa.

Tối đa 3 vòng cho một task. Vòng 3 vẫn còn vấn đề chặn thì dừng task đó, ghi vào plan dòng
`P1.T2: blocked after 3 review rounds` kèm danh sách vấn đề, và báo user. Không mở vòng 4, không chuyển sang
phase sau khi phase hiện tại còn task bị chặn.

Mọi vấn đề review nêu trên diff của task đều phải sửa hết, kể cả mức nhỏ, hoặc ghi lý do bác bỏ có bằng chứng
(đoạn code, output lệnh). Khi task qua review, quét repo một lần tìm chỗ cùng lớp lỗi với lỗi đã sửa.

## Bước 7: gate và chốt

Chạy đủ gate trước khi báo xong. Gate của OFA lấy từ `justfile`: `just format-check`, `just lint`,
`just test` (và `just test-sidebar`, `just check-file-size`, `just check-sorted` khi task chạm các phần đó).
Gate không chạy được thì ghi CHƯA CHẠY kèm lý do. Không chạy `cargo fmt` trên cả repo nếu chỉ đổi vài file;
format đúng file đã đổi.

Gọi advisor lần cuối với plan, diff toàn bộ và kết quả gate (đường tắt thì bỏ lần gọi này). Cập nhật status
line trong plan.

Báo user: task nào xong, task nào bị chặn, gate nào xanh, gate nào chưa chạy. Commit chỉ khi user bảo, stage
bằng đường dẫn cụ thể, không stage theo thư mục.

## Dùng token đúng chỗ

Tra cứu rộng giao cho `haiku` hoặc agent `Explore`, nhận kết luận chứ không nhận nội dung file. Không đọc lại
file vừa sửa. Review vòng 2 và 3 chỉ đọc phần vừa sửa. Tiếp tục agent cũ bằng `SendMessage` thay vì spawn
mới. Advisor đắt nhất: không gọi cho task thường đã qua review sạch ở vòng 1.
