# Luật bổ sung cho máy phán đoán (Codex gpt-6-luna)

File này chỉ gửi cho **bộ phán đoán của máy** (Codex, cấu hình ở `machine-judge.json`). Nó không thay luật
nghiệp vụ trong `PROMPT-flyer-business-check.md` và không áp cho bước AI kiểm chứng (Claude). Luật ở đây chỉ
làm rõ cách áp luật nghiệp vụ; nếu mâu thuẫn thì luật nghiệp vụ được ưu tiên.

Sửa file này không cần build lại: lần chạy sau tự gửi luật mới cho Codex (đáp án đã lưu của lần trước không dùng
lại vì luật đã đổi). Mỗi luật ghi ngày người dùng chốt và dòng thật đã sai, để truy vết.

## R1 — So giá theo đúng đơn vị của List; đơn giá tham khảo không phải giá bán (chốt 2026-10-03)

Lý do: kỳ 1031 毎日来店型版, mã 0264-00 豚肉肩ロースしゃぶしゃぶ用(230g). List: 1パック 598円 (税込645円),
2パック 1000円 (税込1080円). Ô trên tờ rơi in đúng các giá đó và thêm dòng 「100g当たり280円(税込)」. Máy đã lấy
280円 so với 598円 rồi ghi `price_mismatch` — sai.

1. Xác định đơn vị giá của List từ `unit` và `multi_prices` (ví dụ `1パック`, `1袋`, `1コ`, `1本`, `100g`).
2. Chỉ so với giá trên tờ rơi **cùng đơn vị** đó:
   - List theo gói/cái (`1パック`, `1袋`, `1本`, `1コ`, …) → so giá của gói/cái. List có nhiều mức (`2パック 1000円`,
     よりどり…) thì so từng mức với mức tương ứng trong `multi_prices`.
   - List theo khối lượng (`100g`) → so giá theo 100g trên tờ rơi.
3. Dòng **đơn giá tham khảo** in kèm giá gói — `100g当たり…円`, `100ｇ当り…円`, `1個当たり…円`, `1枚当たり…円`,
   `1本あたり…円` — không phải giá bán khi đơn vị List là gói/cái; không dùng nó để kết luận giá sai.
4. Giá gói (hoặc một mức nhiều gói) trên tờ rơi khớp List → coi là giá khớp, dù đơn giá tham khảo khác số với List.
5. Chỉ ghi `price_mismatch` khi giá **cùng đơn vị** trên tờ rơi khác List. Không tìm thấy giá cùng đơn vị trong
   ảnh/chữ → `unsure`, không ghi `price_mismatch`.
