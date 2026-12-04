OPENDATALOADER + FLYER CHECK - WINDOWS X64
==========================================

Thanh phan da duoc dong goi:
- OpenDataLoader PDF va Java 21 LTS
- Flyer Check 0.3.0 (chuong trinh Rust, flyer-check.exe)

May client KHONG can cai Java hay sua PATH, va KHONG dung Python.
Bo cai chay offline va khong can quyen Administrator.

1. Khoi dong
------------

Mo shortcut "Flyer Check" tren Desktop hoac Start Menu.
Bo cai da tu dong chay check-environment.cmd. Neu can kiem tra lai:

  check-environment.cmd

Ket qua dung:
- OpenDataLoader is ready.
- Flyer Check is ready.

2. Kho du lieu List
-------------------

Du lieu List duoc luu co dinh tai:

  %LOCALAPPDATA%\FlyerCheck\store

Kho nay nam NGOAI thu muc cai dat nen go cai dat khong xoa du lieu ky truoc.
Kho chi luu thong tin san pham doc tu cac file List (<ky>号YO....pdf), khong
luu ket qua doc tu to roi. Muon doi cho luu thi dat bien FLYER_CHECK_STORE
truoc khi chay.

Moi lan nap List cua ky moi, toan bo san pham ky cu bi thay bang ky moi.

3. Kiem ke va doc List
----------------------

  flyer-check.cmd --data-dir "C:\du-lieu-flyer" inventory
  flyer-check.cmd --data-dir "C:\du-lieu-flyer" list --show-overridden

4. Kiem tra nghiep vu hai mat A+B (cach dung chinh)
---------------------------------------------------

  flyer-check.cmd ^
    --output-dir "C:\ket-qua-flyer\job-1003" ^
    check --combined-report --face A --edition "毎日来店型版" --issue 1003 ^
    --proof-file "C:\du-lieu-flyer\1003_A_....pdf" ^
    --companion-proof "C:\du-lieu-flyer\1003_B_....pdf" ^
    --list-file "C:\du-lieu-flyer\1003号YO....pdf" ^
    --list-file "C:\du-lieu-flyer\1003号YO....pdf" ^
    --provided-list-required --debug-json --lang vi

Mat A va mat B la hai mat cua CUNG mot to roi nen chay chung mot lan, ra MOT
bao cao. San pham chi co o mot mat khong phai la loi.

Lap lai --list-file cho tung file List cua ky do.

5. Phan AI kiem chung (tuy chon)
--------------------------------

Bao cao do may sinh ra da du cac muc 1,2,2b,3,4,5. Rieng cac dong
"AI kiem chung" thi can mot AI (ChatGPT, Claude...) doc to roi va ghi them.

Cac prompt nam trong thu muc "prompts", moi nghiep vu co ban tieng Viet va ban
tieng Nhat:

  PROMPT-flyer-business-check.md (vi) / PROMPT-チラシ業務総合チェック.md (ja)
      Kiem tra nghiep vu to roi day du (muc 1,2,2b,3,4,5). Dung sau khi chay
      lenh o muc 4, hoac de AI chay tron bo.

  PROMPT-check-missing-products-in-flyers.md (vi) / PROMPT-チラシ商品未掲載・画像未配置チェック.md (ja)
      Chi kiem san pham thieu va o thieu anh trong to roi.

  PROMPT-list-price-validity-check.md (vi) / PROMPT-商品価格・有効期間照会.md (ja)
      Tra gia va han hieu luc cua mot san pham tu kho List da luu.

Cach dung: dinh kem cac file List + hai mat to roi vao khung chat, roi yeu cau
AI kiem tra theo nghiep vu trong file prompt tuong ung.

Muon dung Claude hoac ChatGPT ngay trong VSCode de AI tu chay lenh va tu viet
bao cao, xem thu muc:

  workspace-mau\

Chep ca thu muc do ra cho lam viec cua ban (vi du Documents\FlyerCheck-work),
mo bang VSCode, doc file HUONG-DAN.txt trong do. Hai file CLAUDE.md va AGENTS.md
da cau hinh san de AI goi dung bo cai tren may nay.

6. Kiem tra to roi day du qua OpenDataLoader
--------------------------------------------

  flyer-check.cmd ^
    --data-dir "C:\du-lieu-flyer" ^
    --output-dir "C:\ket-qua-flyer" ^
    check --face A --edition "NICHJOU" --store 228 ^
    --edition-map "examples\edition-map.example.json" ^
    --backend odl --cell-source odl ^
    --crops "C:\ket-qua-flyer\crops"

Thay NICHJOU bang ten edition dung trong ten file PDF thuc te.
Bao cao JSON va Markdown nam trong:

  C:\ket-qua-flyer\reports

Luu y:
- File trong examples chi la MAU. Phai thay bang cau hinh edition/cua hang va
  nhom gia da duoc nghiep vu phe duyet truoc khi ket luan chinh thuc.
- Exit code: 0=OK, 1=FAIL, 2=REVIEW_REQUIRED hoac INVALID.
- Luon xem crop de xac nhan bang mat.

7. Chuyen doi PDF truc tiep bang OpenDataLoader
------------------------------------------------

  opendataloader-pdf.cmd -o output -f text,json "C:\tai-lieu.pdf"

8. Go cai dat
-------------

Mo Settings > Apps > Installed apps, chon:

  OpenDataLoader + Flyer Check

Hoac chay Uninstall.cmd trong thu muc cai dat.

Khong tach rieng cac file trong thu muc cai dat.
