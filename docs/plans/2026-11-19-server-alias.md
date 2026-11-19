Status: plan reviewed 2026-11-19
Base: 40345ec3
Path: full (3 code files: Store.kt, Connect.kt, MainActivity.kt + Home.kt one line; additive field in saved JSON)

# APK: alias (tên gọi) cho máy tính đã thêm

## Mục tiêu và phạm vi

Người dùng app Android đặt một tên gọi riêng cho từng máy tính (OFA server) đã ghép đôi, để phân biệt
nhiều máy thay vì nhìn host/IP. Chỉ trên điện thoại, lưu cục bộ; không gửi lên máy tính, không đổi
protocol, không đổi desktop.

Không làm: đồng bộ alias giữa các điện thoại, đổi tên thiết bị điện thoại mà máy tính thấy (`name`
trong PairScreen là tên điện thoại, không liên quan).

## Hành vi mong đợi

- Danh sách máy (`ServersScreen`): mỗi thẻ có nút bút chì cạnh nút xoá. Bấm mở hộp thoại với ô nhập
  điền sẵn alias hiện tại (hoặc rỗng), nút Lưu / Huỷ.
  - Nhập `Máy văn phòng` → Lưu → thẻ hiện `Máy văn phòng` ở dòng tiêu đề, dòng dưới vẫn là origin.
  - Xoá trắng (hoặc chỉ khoảng trắng) → Lưu → bỏ alias, thẻ hiện lại tên mặc định (host).
  - Dài hơn 40 ký tự → ô nhập cắt ở 40 (cùng `MAX_NAME`).
  - Alias được `trim()`.
- Header màn Home: `alias ?: overview?.company ?: server.name`.
- Ghép đôi lại cùng origin (`Store.put`) giữ alias cũ nếu bản ghi mới không có alias.
- Token hết hạn (`SignOut.Expired`): `store.remove` chạy trước khi Pair lại, nên alias được mang theo
  `Route.Pair(origin, alias)` (Route không có Saver, chỉ `remember`) và áp vào bằng
  `store.put(it.copy(alias = current.alias))`. Bấm Remove (xoá máy) thì alias mất theo, đúng ý.

## Dữ liệu lưu

`Server` thêm trường `alias: String? = null`. JSON trong prefs `servers` thêm key `alias` chỉ khi khác
null. Đọc bằng `optString("alias").trim().ifEmpty { null }`: bản cũ không có key → `null` (tương thích
ngược). App cũ đọc dữ liệu mới bỏ qua key thừa
(tương thích xuôi khi hạ cấp). `name` giữ nguyên ý nghĩa (host lúc ghép đôi), không ghi đè.

Thêm `val Server.label: String get() = alias ?: name` để UI dùng một chỗ.

## File bị chạm

- `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/Store.kt`: trường `alias`, `label`,
  load/save key `alias`, `fun rename(origin, alias): List<Server>`; logic list thuần tách thành
  extension top-level để test được không cần SharedPreferences/org.json:
  `List<Server>.putting(server)` (giữ alias cũ), `List<Server>.renamed(origin, alias)` (trim, rỗng → null,
  cắt `MAX_ALIAS = 40`).
- `.../remote/Connect.kt`: `ServersScreen` thêm tham số `rename: (Server, String) -> Unit`;
  `ServerCard` hiện `server.label`, nút `Icons.Rounded.Edit`, `AlertDialog` nhập tên (theo mẫu
  `AlertDialog` có sẵn ở `Home.kt:513`, `AgentsTab.kt:203`; `SaasMenu` chỉ là dropdown).
- `.../remote/MainActivity.kt`: nối `rename = { s, a -> servers = store.rename(s.origin, a) }`;
  `Route.Pair` thêm `alias: String? = null`, truyền từ `signedOut` khi Expired, áp vào lúc `paired`.
- `.../remote/Home.kt:366`: `title = server.alias ?: overview?.company ?: server.name`.
- `android/app/src/main/res/values/strings.xml`, `values-vi/strings.xml`: `rename` ("Rename" / "Đổi tên"),
  `alias_title` ("Name this computer" / "Đặt tên cho máy này"), `alias_hint` ("Leave empty to use the
  address" / "Để trống để dùng địa chỉ"), `save` ("Save" / "Lưu"; chưa có trong strings.xml, `cancel` đã có — dùng lại).
- Test mới: `android/app/src/test/java/io/github/thangvofastboy/ofa/remote/StoreTest.kt`.

## Rủi ro

- Dữ liệu người dùng: chỉ thêm key, không migration. Token không bị đụng; `rename` không đổi `token`/`origin`.
- `Route.Home(server)` giữ object cũ: đổi tên chỉ làm ở màn Servers, mở lại sẽ lấy object mới. Không vấn đề.
- Store.kt chứa token → task nghiêm trọng: test trước, opus/high, review opus/high + advisor.
- Đan xen với việc chưa commit: cả hai `strings.xml` đã có hunk của tap-to-click, nên lúc commit phải
  stage theo hunk (hoặc commit tap-to-click trước). `assembleDebug` sẽ build lần đầu code tap-to-click
  (`Terminal.kt`, `Api.kt`, `TapTest.kt`); lỗi ở đó không thuộc việc alias.
- Kích thước file: Connect.kt 373 dòng, còn xa giới hạn 1000.
- Giao diện: alias dài bị ellipsis (đã có `maxLines = 1`).

## Kiểm thử

- `StoreTest.kt`: `renamed` đặt/xoá/trim/cắt 40, không đụng máy khác; `putting` giữ alias khi ghép lại,
  thay alias khi bản mới có alias, thêm mới khi origin mới.
- `cd android && ./gradlew testDebugUnitTest assembleDebug` (chỉ chạy khi user bảo, theo memory).
- `org.json` là stub trong JUnit thuần, nên phần đọc/ghi đĩa không được test tự động. Thử tay bắt buộc:
  cài đè APK mới lên dữ liệu cũ → các máy cũ vẫn hiện và vẫn kết nối được.
- Thử tay: điện thoại hẹp, alias dài + chip Tailscale + bút chì/xoá/mũi tên không đè nhau.
- Thử tay: đặt alias, kill app mở lại vẫn còn; xoá trắng trở về host; header Home hiện alias; dark/light.

## Câu hỏi mở

Không còn (alias khi Expired đã xử lý ở trên).
