"""Tìm file List chỉ chứa một phần trang của file List khác cùng lượt in (người dùng chốt 2026-10-08).

Cách dùng: python scripts/list-subset-check.py <mọi file List của job>

Gom file theo dấu thời gian `YO<12 số>` trong tên file. Trong cùng lượt in, file có tập trang `N of M` nằm
trọn trong tập trang của file khác là file con. So từng trang con với trang cùng số của file đủ: chữ (bỏ khoảng
trắng) và hình đen–xám (dấu X hủy, ô tô xám của lưới cửa hàng). Nét màu do người phụ trách tô thêm (gạch đỏ…)
được bỏ qua vì không phải nội dung List.

Mỗi file con in một dòng:
  BỎ    | <file con> | nằm trong | <file đủ> | n/m trang | trang khác: []      → chỉ truyền file đủ cho flyer-check
  KHÁC  | <file con> | nằm trong | <file đủ> | n/m trang | trang khác: [...]   → dừng, hỏi người dùng
Không có file con nào: in `KHÔNG CÓ`.

Ví dụ kỳ 1010: 1010号YO202609021800済.pdf (119/212 trang, có gạch đỏ) nằm trong 1010号YO202609021800_IY不要分.pdf.
"""

import collections
import re
import sys

import fitz

sys.stdout.reconfigure(encoding="utf-8")


def neutral(color):
    return not color or max(color) - min(color) <= 0.15


def pages(path):
    out = {}
    for page in fitz.open(path):
        text = page.get_text()
        label = re.search(r"(\d+) of (\d+)", text)
        if not label:
            continue
        shapes = sorted(
            (d.get("type") or "", tuple(round(v, 1) for v in d["rect"]), tuple(round(c, 2) for c in (d.get("fill") or ())))
            for d in page.get_drawings()
            if neutral(d.get("color")) and neutral(d.get("fill"))
        )
        out[(int(label[1]), int(label[2]))] = (re.sub(r"\s+", "", text), shapes)
    return out


def main(paths):
    groups = collections.defaultdict(list)
    for path in paths:
        stamp = re.search(r"YO(\d{12})", path)
        if stamp:
            groups[stamp[1]].append(path)
    found = False
    for members in groups.values():
        if len(members) < 2:
            continue
        data = {path: pages(path) for path in members}
        for small in members:
            for big in members:
                if small == big or not data[small] or not set(data[small]) < set(data[big]):
                    continue
                found = True
                diff = sorted(key[0] for key in data[small] if data[small][key] != data[big][key])
                verdict = "BỎ" if not diff else "KHÁC"
                print(f"{verdict} | {small} | nằm trong | {big} | {len(data[small])}/{len(data[big])} trang | trang khác: {diff[:20]}")
    if not found:
        print("KHÔNG CÓ")


if __name__ == "__main__":
    main(sys.argv[1:])
