# HCleaner

**Dọn ổ đĩa trên Windows 11 và biết rõ từng tệp trước khi dọn.**

HCleaner là dự án của Hai Truong IT dành cho người dùng Windows và lập trình viên. Mục tiêu là giúp bạn tìm thư mục chiếm nhiều dung lượng, hiểu vì sao một tệp được đề xuất dọn và chọn những gì cần giữ lại.

> **Đang lên kế hoạch** · Chưa có bản cài đặt. Mã theme Shopify hiện có trong kho không phải mã nguồn ứng dụng HCleaner.

## Bản đầu tiên dự kiến hoạt động thế nào?

1. **Quét** thư mục tạm của tài khoản Windows hiện tại ở chế độ chỉ đọc.
2. **Xem trước** đường dẫn, dung lượng, ngày sửa đổi và lý do đề xuất từng tệp.
3. **Loại trừ** tệp hoặc thư mục cần giữ, rồi xác nhận danh sách đã chọn.
4. **Chuyển vào Thùng rác** sau khi kiểm tra lại từng tệp. Bỏ qua tệp đã thay đổi, bị khóa hoặc không thể chuyển vào Thùng rác.
5. **Xem kết quả** với dung lượng đã chuyển vào Thùng rác và dung lượng trống thực tế được báo riêng.

## Dọn theo từng dự án

Một thư mục `target` của Rust có thể chiếm nhiều GB. Trước khi dọn, bạn cần biết nó thuộc dự án nào và lần biên dịch tiếp theo sẽ phải tạo lại những gì.

HCleaner dự kiến nhận diện dự án qua các tệp như `Cargo.toml` và `package.json`, sau đó hiển thị dung lượng của `target`, `node_modules` hoặc `.next` theo từng dự án. Người dùng sẽ tự chọn từng mục. Tên thư mục riêng lẻ không đủ để kết luận rằng có thể xóa.

## Lộ trình dự kiến

| Giai đoạn | Phạm vi |
| --- | --- |
| Dọn tệp tạm | Quét, xem trước, loại trừ, chuyển vào Thùng rác và lưu lịch sử cục bộ |
| Trình duyệt và lập trình | Phân biệt bộ nhớ đệm với dữ liệu đăng nhập, thống kê thư mục build và thư viện theo dự án |
| Phân tích ổ đĩa | Bản đồ dung lượng, tệp lớn, tệp trùng và mô hình AI lưu trên máy |

## Thiết kế kỹ thuật

- **Rust** đảm nhiệm quét, kiểm tra đường dẫn và xử lý tệp.
- **Tauri 2, React và TypeScript** là bộ công nghệ dự kiến cho giao diện tiếng Việt và tiếng Anh.
- **SQLite** lưu cấu hình, danh sách loại trừ và lịch sử trên máy. Thiết kế ưu tiên hoạt động ngoại tuyến.

## Góp ý

Bạn muốn HCleaner nhận diện loại bộ nhớ đệm nào? [Mở một issue](https://github.com/haitruonginfotech/HCleaner/issues) kèm tên ứng dụng và ví dụ đường dẫn đã ẩn thông tin cá nhân.
