# Nghiệp vụ kiểm tra tờ rơi — bản tóm tắt cho người dùng

Hệ thống đối chiếu **List sản phẩm (販促商品リスト)** với **bản in thử tờ rơi (色校)**
rồi chỉ ra chỗ lệch. Mọi kết luận đều kèm bằng chứng: tên file, trang, toạ độ vùng chữ
và ảnh cắt.

## 1. Sáu mục của báo cáo

| Mục | Màu | Nghĩa |
|---|---|---|
| ① Thiếu sót khi đăng | 🟠 Cam | List có sản phẩm nhưng không tìm thấy trên tờ rơi |
| ② Cần xác nhận | 🟡 Vàng | Chưa đủ bằng chứng để kết luận, người phụ trách quyết |
| ③ Thiếu ảnh | 🖼️ Xanh dương | Ô sản phẩm chưa có ảnh, hoặc còn khối xám |
| ④ Đăng sai/nhầm, đăng trùng | 🔴 Đỏ | Trên tờ rơi có, nhưng không có trong List kỳ này |
| ⑤ Đối chiếu đúng | 🟢 Xanh lá | Khớp cả tên lẫn giá với List |

Mã thoát của lệnh: `0` = sạch, `1` = có lỗi cần xử lý, `2` = sai cấu hình.

## 2. Các luật nghiệp vụ đang áp dụng

**Hai mặt là một tờ rơi.** Mặt A và mặt B mang hai tập sản phẩm khác nhau. Sản phẩm chỉ
có ở một mặt **không phải lỗi**. Vì vậy hai mặt luôn chạy chung một lần và ra **một**
báo cáo. Một mã chỉ bị coi là thiếu sót khi không có ở **cả hai** mặt. Không suy ra mặt
từ cột `日付`.

**Xanh lá phải khớp cả tên lẫn giá.** Khi List có giá đủ để kết luận mà vùng ô trên tờ
rơi không có đúng bộ giá đó (ô `¥000`, giá khác, hoặc tên khớp nhầm sang ô bên cạnh),
mã chuyển sang ② để người phụ trách xác nhận. Vẫn giữ xanh khi không thể kết luận về
giá: List chưa có giá chính thức, giá nhóm `①店のみ` chưa chỉ định cửa hàng, hoặc đủ bộ
giá nằm ngay vùng lân cận của ô.

**Kỳ mới đè kỳ cũ.** Mỗi lần nạp List của kỳ mới, toàn bộ sản phẩm kỳ cũ bị thay bằng
kỳ mới, kể cả sản phẩm bị bỏ và sản phẩm bị dấu X hủy. Kho chỉ giữ **một kỳ hiện hành**.

**Kho chỉ chứa dữ liệu List.** Kho lưu tên, giá, đơn vị, `複数売価`, giá nhóm, `%引`,
ngày bán, đợt bán, bộ phận, mẫu cửa hàng — tất cả đọc từ file List. Không lưu bất cứ
thứ gì đọc từ tờ rơi. Câu hỏi về giá hay hạn hiệu lực được trả lời từ kho này, không
phải từ tờ rơi.

**Phải nạp đủ file List của kỳ.** Thiếu một file List thì sản phẩm trong đó bị báo nhầm
thành đăng thừa ở mục ④.

**Dòng đỏ không bị lọc bớt.** Mỗi dòng ④ được gắn thêm một nhãn **Phân loại** để người
soát biết khối chữ đó là gì: tiêu đề khu vực, chú thích, mảnh chữ của sản phẩm khác,
chữ mẫu chưa thay, hay sản phẩm thật không có trong List.

## 3. Phần AI kiểm chứng

Máy chỉ kết luận được dựa trên chữ trong file PDF. Phần nhìn bằng mắt do AI trong khung
chat làm, ngay trong cùng lần chạy, theo prompt `prompts\PROMPT-flyer-business-check.md`:

- **Bước 2** — kiểm chứng mọi dòng 🔴 ④: khối chữ đó có phải tên sản phẩm thật không.
- **Bước 3** — kiểm chứng mọi dòng 🟠 ①: sản phẩm có thật sự vắng mặt trên cả hai mặt không.
- **Bước 4** — kiểm chứng các dòng 🟡 ② bị giữ lại vì giá: ô `¥000`, giá khác, hay máy đọc sai.

AI ghi thêm dòng `AI kiểm chứng: Đồng ý / Không đồng ý / Không chắc` kèm lý do, **không
đổi màu, không đổi mục, không đổi số lượng**. Cuối mục ① và ④ có dòng tổng hợp số lượng.

Vì đây là phán đoán, hai AI khác nhau có thể ghi khác nhau ở vài dòng. Phần máy chạy thì
luôn cho cùng một kết quả với cùng bộ file đầu vào.

## 4. Người phụ trách nên xem theo thứ tự nào

1. **④ dòng AI xác nhận là sản phẩm thật không có trong List** — nguy cơ đăng nhầm thật.
2. **① dòng AI ghi "Không đồng ý"** — máy báo thiếu nhầm, cần sửa lại cách đọc.
3. **③ thiếu ảnh**.
4. **② mọi dòng Không chắc**.
5. **⑤** chỉ cần soát ngẫu nhiên vài dòng.

Ô giá `¥000` và ô trống không còn được kiểm / báo (bỏ mục ④b từ 2026-10-06).

## 5. Prompt có sẵn

| File tiếng Việt | Bản tiếng Nhật | Dùng khi |
|---|---|---|
| `PROMPT-flyer-business-check.md` | `PROMPT-チラシ業務総合チェック.md` | Kiểm tra nghiệp vụ tờ rơi đầy đủ, sáu mục |
