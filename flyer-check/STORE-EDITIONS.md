# Phân loại cửa hàng theo bản (版) — 店舗の版区分

> **Tra cứu và hiển thị.** Dùng khi trả lời câu hỏi trong chat hoặc khi viết lý do ở bước AI kiểm chứng,
> để biết một cửa hàng / sản phẩm / List đang thuộc bản nào. `flyer-check` đọc `store-editions.json` để ghi
> lọc cột 非実施店 theo bản của tờ rơi cho mỗi dòng ① trong báo cáo (chỉ hiển thị) — **chỉ với bản 色校**; bản
> 最終/印刷用 lọc theo ô 広告実施店 của tờ rơi, không hiện cửa hàng ngoài ô (người dùng chốt 2026-10-23).
> **Không** thay ô 「広告実施店」 in trên tờ rơi và **không** phải `edition_map` đã duyệt; không dùng để lọc
> cửa hàng hay đổi kết luận. Khi bảng này khác với ô 「広告実施店」 của tờ rơi hoặc với List, dữ liệu trên
> tờ rơi / List là căn cứ; chỉ ghi chú sự khác biệt để người phụ trách xác nhận. Ngoại lệ là nghiệp vụ: mục 「Đã xóa vĩnh viễn」 và 「Giới hạn cửa hàng theo dạng tờ rơi」 (IY3) bên dưới.
>
> **参照・表示用。** チャットでの質問や AI 検証の理由記述で、店舗・商品・List がどの版に属するかを確認する。
> `flyer-check` は `store-editions.json` を読み、①の各行の非実施店をチラシの版の店舗に絞る（表示のみ、**色校のみ**。
> 最終・印刷用はチラシの広告実施店欄で絞り、欄にない店舗は表示しない。利用者確定 2026-10-23）。チラシの
> 「広告実施店」欄や承認済み `edition_map` の代わりにはせず、絞り込みや判定には使わない。チラシや List と
> 食い違う場合はそちらを正とし、差異を注記する。例外（業務ルール）：下記「削除済み」と「チラシ種別ごとの店舗限定」（IY3）。

Dữ liệu máy đọc: [store-editions.json](store-editions.json) (cùng nội dung).

## 日常型版 — 68 cửa hàng / 68店舗

| Mã | Cửa hàng | Mã | Cửa hàng | Mã | Cửa hàng |
|---|---|---|---|---|---|
| 202 | 下板橋 | 237 | 花野井 | 279 | 北金目 |
| 204 | 磯子 | 238 | 大倉山 | 280 | 東道野辺 |
| 206 | 八柱さく | 239 | 藤沢六会 | 282 | 八千代台 |
| 207 | 柳崎 | 240 | 中浦和 | 283 | 東砂 |
| 208 | 久里浜 | 241 | 横須賀 | 285 | 六高台 |
| 212 | 桶川 | 242 | 立場 | 286 | 幸手 |
| 213 | 戸塚深谷 | 243 | 田名 | 287 | 六浦 |
| 214 | 夏見台 | 245 | 越谷赤山 | 288 | 入間扇台 |
| 215 | 越谷花田 | 247 | 八千代村 | 289 | 花見川 |
| 216 | 成瀬 | 249 | 東岩槻 | 291 | 酒匂 |
| 217 | 二ツ家 | 250 | 東小金井 | 292 | 南原 |
| 218 | 柏葉公園 | 251 | かなまち | 293 | 辻堂太平 |
| 219 | 東大宮 | 257 | 江戸川台 | 294 | 都町 |
| 220 | 小豆沢 | 263 | 伊勢原 | 295 | 東逗子 |
| 221 | 厚木妻田 | 265 | 三室 | 297 | 練馬平和 |
| 222 | 新座馬場 | 266 | 新柏 | 298 | 港南中央 |
| 223 | 入間 | 268 | 青葉台 | 299 | 青戸 |
| 226 | 所沢花園 | 271 | 港北 | 310 | 中野 |
| 227 | 成田 | 272 | 大和中央 | 313 | 厚木 |
| 228 | もねの里 | 274 | 東村山 | 315 | 上大岡 |
| 232 | 川崎野川 | 276 | ララ川口 | 317 | P五香 |
| 235 | 保谷 | 277 | モラ菖蒲 | 318 | せんげん |
| 236 | ちはら台 | 278 | 南毛利 |  |  |

## 毎日来店型版 — 11 cửa hàng / 11店舗

| Mã | Cửa hàng | Mã | Cửa hàng |
|---|---|---|---|
| 270 | 中町 | 305 | 早稲田 |
| 275 | 妙蓮寺 | 306 | 王子 |
| 281 | 日進 | 307 | 石神井公 |
| 301 | 千住 | 309 | 小手指 |
| 303 | 阿佐谷 | 311 | 三ノ輪 |
| 304 | 練馬高野 |  |  |

## 郊外小型版 — 21 cửa hàng / 21店舗

| Mã | Cửa hàng | Mã | Cửa hàng |
|---|---|---|---|
| 203 | 習志野台 | 267 | 下前 |
| 205 | 富士見 | 269 | 都賀 |
| 210 | 谷津 | 273 | 草加 |
| 211 | 平和台 | 284 | 秦野緑 |
| 231 | 芝前川 | 296 | 厚木イン |
| 234 | 鴨宮 | 308 | 鎌ヶ谷 |
| 244 | 大宮南中 | 314 | 梅島 |
| 248 | 野田川間 | 316 | P西新井 |
| 258 | 咲が丘 | 319 | P湘南台 |
| 259 | 藤原 | 320 | P野田 |
| 261 | 西大竹 | | |

## 🔒 Giới hạn cửa hàng theo dạng tờ rơi / チラシ種別ごとの店舗限定（2026-10-23）

| Dạng tờ rơi (tên 版 chứa) | Chỉ đọc các cửa hàng |
|---|---|
| **IY3** (ví dụ `IY3店舗版`) | **505 洋光台, 508 桂台, 588 新田** |

- Người dùng chốt 2026-10-23: đọc tờ rơi dạng IY3 thì chỉ giới hạn cửa hàng là 505, 508, 588. **Đây là nghiệp vụ**
  (đổi phạm vi kiểm), không chỉ hiển thị: sau khi đọc ô 広告実施店 (máy đọc, hoặc `flyer-stores.json` AI đọc từ ảnh),
  `flyer-check` chỉ giữ các mã này, bỏ mọi cửa hàng khác (ví dụ 三郷・草加・能見台 trong câu 「…店では別チラシで
  セール開催中です」).
- **Máy không đọc được ô** (hoặc chỉ đọc ra cửa hàng ngoài danh sách) → coi như không đọc được ô 広告実施店 → **AI đọc từ
  ảnh** rồi chạy lại với `--flyer-stores`.
- Dữ liệu máy đọc: mục `store_limits` của `store-editions.json`. Đổi cửa hàng chỉ cần sửa bảng (không build lại).

## 🚫 Đã xóa vĩnh viễn / 削除済み（2026-10-22）

- **201 勝田台**, **209 石神井** (日常型版), **302 立石** (毎日来店型版), **312 新宿富久** (日常型版):
  người dùng chốt ngày 2026-10-22 **xóa vĩnh viễn khỏi nghiệp vụ**. Đây **không** phải 307 石神井公 (毎日来店型版, vẫn còn).
- `flyer-check` bỏ các mã này khỏi lưới List và khỏi ô 広告実施店 của tờ rơi (`REMOVED_STORES` trong
  `rust/flyer-check/src/models.rs`, cùng 233/340), nên chúng **không xuất hiện trong báo cáo** (非実施店,
  cửa hàng của tờ rơi, cảnh báo 1 cửa hàng, giá nhóm…). AI cũng không nhắc tới chúng trong chat/báo cáo.
- Danh sách 版 mới người dùng dán vào mà còn các mã này → hỏi lại, **không tự thêm lại**.

## ⬜ Ngoài phạm vi / 対象外

- **233 西落合**, **340 西馬込**: bị gạch chéo, loại (斜線・除外).
- **Mã từ 500 trở lên** và khung **「IY関西」**: thuộc khối khác nên ngoài phạm vi của ba bản trên (trừ các cửa hàng ở
  mục 「Giới hạn cửa hàng theo dạng tờ rơi」, ví dụ IY3 → 505/508/588).
                            Một số tên cửa hàng có cả mã khối 201–399 lẫn mã 500+ (ví dụ 東村山 274/504, 立場 242/554,
  伊勢原 263/519): chỉ mã khối 201–399 thuộc bảng này.

## Ghi chú tra cứu

- Mã 201–320 **không có** trong ba bản trên (ngoài 233 và các mã đã xóa vĩnh viễn 201, 209, 302, 312): 224, 225, 229, 230, 246, 252, 253, 254,
  255, 256, 260, 262, 264, 290, 300. Gặp các mã này thì **không tự suy** bản; ghi “không có trong
  bảng phân loại” để người phụ trách xác nhận.
- Tên bản dùng đúng chữ Nhật như trong tên file tờ rơi (`<kỳ>_<A|B>_<版>_…pdf`): 日常型版, 毎日来店型版,
  郊外小型版.
- Cập nhật bảng: bảng đổi theo chỉ đạo của khách hàng. Khi người dùng dán danh sách mới vào chat
  (dạng `<tên bản>= <N>店舗` + `<mã> <tên> / …` + `⬜ 対象外`), ghi đè cả file này và
  `store-editions.json` theo danh sách mới, rồi báo phần khác biệt. Quy trình ở mục "Tra cứu phân
  loại cửa hàng theo bản" của `CLAUDE.md`. Bảng hiện tại khớp danh sách khách hàng gửi ngày 2026-10-01, trừ 4 cửa hàng xóa vĩnh viễn ngày 2026-10-22.

## 📋 Danh sách đăng tờ rơi (掲載商品リスト) dùng bảng riêng（2026-11-27）

- Từ 2026-11-27 (người dùng chốt), chức năng 掲載商品リスト (xuất chênh lệch List + phân tích List) **không đọc** file này nữa mà
  đọc `list-alloc-stores.json` (cùng thư mục, cùng cấu trúc). Sửa file này chỉ đổi kiểm tra tờ rơi York; sửa
  `list-alloc-stores.json` chỉ đổi 掲載商品リスト.
- **293 辻堂太平** (日常型版) và **309 小手指** (毎日来店型版): xoá khỏi 掲載商品リスト ngày 2026-11-27, rồi **khôi phục lại cùng ngày**
  (người dùng: cửa hàng đọc đổi theo kì). Hai mã này cùng 259 藤原 nằm trong `not_in_use` của `list-alloc-stores.json` = **mặc định
  bỏ tích**; muốn đọc thì tích trên trang. Kiểm tra tờ rơi York vẫn giữ 293, 309 như bảng trên.

## ☑ 掲載商品リスト: tích chọn cửa hàng đọc theo kì（2026-11-27）

- Trên trang 掲載商品リスト (cả xuất chênh lệch List và phân tích List) có nút 「Cửa hàng đọc N/M」 cạnh nút đính kèm: mở bảng tích
  chọn chia theo bản (日常型版 — trong đó khung IY3店舗 —, 毎日来店型版, 郊外小型版), tích / bỏ cả bản hoặc từng cửa hàng.
- Lựa chọn **dùng chung** cho mọi tài khoản và cả hai trang, lưu ở `<thư mục dữ liệu>\list-alloc\store-selection.json` (chỉ ghi
  mã bỏ tích). Hai người cùng sửa: người lưu sau nhận báo 「vừa được người khác đổi」 và phải xem lại.
- Chưa lưu lần nào → mặc định = `not_in_use` của `list-alloc-stores.json` (259 / 293 / 309) → kết quả giống hệt trước.
- Mỗi lượt chụp lựa chọn lúc gửi: thư mục kết quả có `stores.json` (bảng của lượt, `not_in_use` = cửa hàng bỏ tích), bong bóng
  lượt ghi 「Không đọc N cửa hàng: …」. Đổi lựa chọn sau đó không đổi kết quả lượt cũ (kể cả khi sửa lại Excel của lượt đó).
- Cửa hàng bỏ tích bị bỏ khỏi lưới cửa hàng của Excel (dòng 「[Excel] 未使用店○」); bảng `list-alloc-stores.json` không bị sửa.
