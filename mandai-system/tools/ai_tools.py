# -*- coding: utf-8 -*-
"""Công cụ cho bước AI kiểm chứng của shusei-check (万代 修正リスト) — chạy song song nhiều AI.

Người dùng 2026-11-25: job 37 phút vì một AI mở lần lượt 43 tấm ảnh ⑤. Chia ⑤ cho nhiều AI chạy cùng lúc, ①②④ một AI.
Công cụ chỉ CHUẨN BỊ dữ liệu cho AI xem và GỘP kết luận; không quyết định mục nào (chương trình shusei-check quyết).

    python ai_tools.py prepare <job_dir> --proof <表.pdf> --proof <ウラ.pdf> [--shards 3]
    python ai_tools.py clip <pdf> <x0> <y0> <x1> <y1> <out.png> [dpi]
    python ai_tools.py find <job_dir> <chữ cần tìm> [<chữ khác> ...]
    python ai_tools.py merge <job_dir>

`prepare` ghi vào `<job_dir>/内部データ/ai/`:
  manifest.json             danh sách phần việc
  clean-<k>/sheet_NN.png    ảnh ghép 6 ô của các dòng ⑤ thuộc phần k (mỗi ô: tâm = ô chương trình đã khớp, nhãn = dữ liệu List)
  clean-<k>/rows.tsv        các dòng ⑤ của phần k (# trong ảnh ↔ finding_id)
  other-1.txt               dòng List chưa thấy trên tờ rơi (`not_on_flyer`: ① và ② có セールスコピー)
  other-2.txt               các dòng còn lại của ② ③ ④ (ô trên tờ rơi cần xác nhận)
  pages/<mặt>_full.png, <mặt>_rXcY.png   ảnh cả trang và 9 mảnh phóng to
  pages/<mặt>_lines.tsv     chữ trên tờ rơi theo dòng, kèm toạ độ (pt)
Kết luận của từng AI: `内部データ/ai/review-clean-<k>.json`, `内部データ/ai/review-other-<m>.json` (dạng {"reviews": [...]}).
`merge` gộp thành `<job_dir>/ai-review.json` và báo dòng trùng / lạ / còn thiếu. AI chính bổ sung / sửa bằng
`内部データ/ai/review-fix.json` (được ưu tiên hơn kết luận cùng dòng của AI phụ).
"""
import glob
import json
import os
import sys

sys.stdout.reconfigure(encoding="utf-8")

CELL_HW, CELL_HH = 110, 85      # nửa bề ngang / dọc của một ô ảnh (pt) quanh tâm ô đã khớp
CELL_DPI = 130
PER_SHEET, COLS = 6, 3
FONT = "C:/Windows/Fonts/msgothic.ttc"
SECTION_NO = {"listing_omission": "①", "review": "②", "missing_image": "③", "erroneous_listing": "④", "clean": "⑤"}


def report_json(job):
    files = [p for p in glob.glob(os.path.join(job, "内部データ", "*.json")) if os.path.basename(p) != "list-db-used.json"]
    if len(files) != 1:
        raise SystemExit(f"cần đúng một file kết quả .json trong {job}/内部データ, thấy {len(files)}")
    return files[0]


def load(job):
    return json.load(open(report_json(job), encoding="utf-8"))


def first_box(f):
    for e in f.get("evidence") or []:
        if e.get("bbox") and e.get("source_file"):
            return e
    return None


def group_key(f):
    """Các dòng phải do cùng một AI kiểm: cùng Grouping, hoặc cùng セールスコピー + cùng giá."""
    ex = f.get("expected") or {}
    if ex.get("grouping_id"):
        return "g:" + str(ex["grouping_id"])
    if ex.get("sales_copy"):
        return "c:" + ex["sales_copy"] + "|" + str(f.get("price_ex"))
    return None


def cmd_prepare(args):
    import fitz
    from PIL import Image, ImageDraw, ImageFont

    job = args[0]
    proofs, shards = [], 3
    i = 1
    while i < len(args):
        if args[i] == "--proof":
            proofs.append(args[i + 1]); i += 2
        elif args[i] == "--shards":
            shards = max(1, int(args[i + 1])); i += 2
        else:
            raise SystemExit("tham số lạ: " + args[i])
    by_name = {os.path.basename(p): p for p in proofs}
    d = load(job)
    out = os.path.join(job, "内部データ", "ai")
    os.makedirs(os.path.join(out, "pages"), exist_ok=True)
    font = ImageFont.truetype(FONT, 15)
    pages = {}

    def page(source_file):
        if source_file not in pages:
            if source_file not in by_name:
                raise SystemExit(f"thiếu --proof cho {source_file}")
            pages[source_file] = fitz.open(by_name[source_file])[0]
        return pages[source_file]

    findings = d["findings"]
    clean = [f for f in findings if f["business_section"] == "clean" and first_box(f)]
    other = [f for f in findings if not (f["business_section"] == "clean" and first_box(f))]

    def pos(f):
        e = first_box(f); b = e["bbox"]
        return (e["source_file"], round((b[1] + b[3]) / 2 / 60), (b[0] + b[2]) / 2)

    clean.sort(key=pos)
    # Chia đều theo thứ tự vị trí; cả nhóm (Grouping / セールスコピー) theo phần của dòng đầu nhóm.
    size = -(-len(clean) // shards) if clean else 1
    shard_of, group_shard = {}, {}
    for n, f in enumerate(clean):
        k = min(n // size, shards - 1)
        g = group_key(f)
        if g is not None:
            k = group_shard.setdefault(g, k)
        shard_of[f["finding_id"]] = k

    manifest = {"job_dir": job, "report_json": report_json(job), "clean": [], "other": None, "pages": {}}
    for k in range(shards):
        rows = [f for f in clean if shard_of[f["finding_id"]] == k]
        if not rows:
            continue
        sd = os.path.join(out, f"clean-{k + 1}")
        os.makedirs(sd, exist_ok=True)
        cells = []
        with open(os.path.join(sd, "rows.tsv"), "w", encoding="utf-8") as tsv:
            print("#", "sheet", "finding_id", "SIMA", "tên", "quy cách", "List 本体", "List giá", "mặt", "セールスコピー", "まとめ表示名", "chữ máy khớp", "ảnh cắt gốc", sep="\t", file=tsv)
            for n, f in enumerate(rows):
                e = first_box(f); b = e["bbox"]
                cx, cy = (b[0] + b[2]) / 2, (b[1] + b[3]) / 2
                p = page(e["source_file"])
                clip = fitz.Rect(cx - CELL_HW, cy - CELL_HH, cx + CELL_HW, cy + CELL_HH) & p.rect
                pix = p.get_pixmap(clip=clip, dpi=CELL_DPI)
                im = Image.frombytes("RGB", (pix.width, pix.height), pix.samples)
                ex = f.get("expected") or {}
                LEFT, TOP = 16, 54   # lề trắng: chữ List ở trên, mũi tên đỏ ở lề trên và lề trái
                cell = Image.new("RGB", (im.width + LEFT + 3, im.height + TOP), "white")
                cell.paste(im, (LEFT, TOP))
                dr = ImageDraw.Draw(cell)
                dr.text((3, 2), f"#{n} {f.get('list_key') or ''} {f.get('product_name') or ''} {ex.get('size') or ''}"[:42], fill="blue", font=font)
                dr.text((3, 21), f"List 本体{f.get('price_ex')}円 {f.get('price_label') or ''}"[:46], fill="blue", font=font)
                # Hai mũi tên đỏ ở lề: giao của cột ▼ và hàng ▶ là tâm ô chương trình đã khớp (ô của sản phẩm này).
                mx = LEFT + (cx - clip.x0) * CELL_DPI / 72; my = TOP + (cy - clip.y0) * CELL_DPI / 72
                dr.polygon([(mx - 7, TOP - 13), (mx + 7, TOP - 13), (mx, TOP - 1)], fill="red")
                dr.polygon([(2, my - 7), (2, my + 7), (LEFT - 2, my)], fill="red")
                cells.append(cell)
                print(n, f"sheet_{n // PER_SHEET:02d}.png", f["finding_id"], f.get("list_key") or "", f.get("product_name") or "", ex.get("size") or "",
                      f.get("price_ex"), f.get("price_label") or "", f.get("face") or "", ex.get("sales_copy") or "", ex.get("matome_chirashi") or "",
                      (f.get("actual") or {}).get("flyer_text") or "", e.get("crop_path") or "", sep="\t", file=tsv)
        sheets = []
        for s in range(0, len(cells), PER_SHEET):
            grp = cells[s:s + PER_SHEET]
            cw, ch = max(c.width for c in grp), max(c.height for c in grp)
            sheet = Image.new("RGB", (COLS * (cw + 4), -(-len(grp) // COLS) * (ch + 4)), "gray")
            for j, c in enumerate(grp):
                sheet.paste(c, ((j % COLS) * (cw + 4), (j // COLS) * (ch + 4)))
            name = os.path.join(sd, f"sheet_{s // PER_SHEET:02d}.png")
            sheet.save(name); sheets.append(name)
        manifest["clean"].append({"part": k + 1, "rows": len(rows), "rows_tsv": os.path.join(sd, "rows.tsv"), "sheets": sheets,
                                  "write_review_to": os.path.join(out, f"review-clean-{k + 1}.json")})

    # ① ② ③ ④ (và ⑤ không có ô): đủ trường để kiểm. Hai phần: 1 = dòng List chưa thấy trên tờ rơi (`not_on_flyer`: ① và
    # ② có セールスコピー), 2 = còn lại (② máy ghép chưa chắc, ③, ④).
    other_parts = [[f for f in other if f["code"] == "not_on_flyer"], [f for f in other if f["code"] != "not_on_flyer"]]
    manifest["other"] = []
    for m, part in enumerate(other_parts, 1):
      if not part:
          continue
      with open(os.path.join(out, f"other-{m}.txt"), "w", encoding="utf-8") as txt:
        for f in part:
              ex = f.get("expected") or {}
              print(f"== {f['finding_id']} {SECTION_NO.get(f['business_section'], '?')} {f['business_section']} {f['code']} | {f.get('list_key') or '—'} {f.get('product_name') or ''} {ex.get('size') or ''} | {f.get('price_label') or ''} | mặt/面: {f.get('face') or ''} | kỳ bán/販売期間: {f.get('day_spec') or ''}", file=txt)
              print(f"   tình trạng/状態: {f.get('message') or ''}", file=txt)
              extra = {k: ex[k] for k in ("sales_copy", "matome_chirashi", "matome_kind", "grouping_id", "scope_label", "list_presence_note", "category_frame") if ex.get(k)}
              if extra:
                  print("   List: " + json.dumps(extra, ensure_ascii=False), file=txt)
              if (f.get("actual") or {}).get("flyer_text"):
                  print("   chữ trên tờ rơi/チラシ上の文字: " + f["actual"]["flyer_text"], file=txt)
              hint = {k: v for k, v in (f.get("hint") or {}).items() if k not in ("sales_copy_lines",)}
              if hint:
                  print("   hint: " + json.dumps(hint, ensure_ascii=False), file=txt)
              for e in f.get("evidence") or []:
                  if e.get("crop_path") or e.get("bbox"):
                      print(f"   bằng chứng/根拠: {e.get('source_file')} bbox={e.get('bbox')} ảnh/画像={e.get('crop_path') or '—'} | {e.get('extracted_value') or ''}", file=txt)
      counts = {}
      for f in part:
          counts[SECTION_NO.get(f["business_section"], "?")] = counts.get(SECTION_NO.get(f["business_section"], "?"), 0) + 1
      manifest["other"].append({"part": m, "rows": len(part), "by_section": counts, "file": os.path.join(out, f"other-{m}.txt"),
                                "write_review_to": os.path.join(out, f"review-other-{m}.json")})

    # Ảnh cả trang, 9 mảnh phóng to, chữ theo dòng — để tìm sản phẩm của dòng ①.
    for name, path in by_name.items():
        p = fitz.open(path)[0]
        face = next((f.get("face") for f in clean if first_box(f)["source_file"] == name and f.get("face") in ("表", "ウラ")), os.path.splitext(name)[0])
        w, h = p.rect.width, p.rect.height
        full = os.path.join(out, "pages", f"{face}_full.png")
        p.get_pixmap(dpi=55).save(full)
        tiles = []
        for r in range(3):
            for c in range(3):
                clip = fitz.Rect(c * w / 3 - 15, r * h / 3 - 15, (c + 1) * w / 3 + 15, (r + 1) * h / 3 + 15) & p.rect
                t = os.path.join(out, "pages", f"{face}_r{r}c{c}.png")
                p.get_pixmap(clip=clip, dpi=115).save(t); tiles.append(t)
        lines = os.path.join(out, "pages", f"{face}_lines.tsv")
        with open(lines, "w", encoding="utf-8") as tf:
            for blk in p.get_text("dict")["blocks"]:
                for ln in blk.get("lines", []):
                    text = "".join(s["text"] for s in ln["spans"]).strip()
                    if text:
                        x0, y0, x1, y1 = ln["bbox"]
                        print(f"{x0:.0f}\t{y0:.0f}\t{x1:.0f}\t{y1:.0f}\t{text}", file=tf)
        manifest["pages"][face] = {"pdf": path, "width_pt": round(w), "height_pt": round(h), "full": full, "tiles_3x3": tiles, "lines_tsv": lines}

    json.dump(manifest, open(os.path.join(out, "manifest.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print("manifest:", os.path.join(out, "manifest.json"))
    for c in manifest["clean"]:
        print(f"⑤ phần {c['part']}: {c['rows']} dòng, {len(c['sheets'])} ảnh ghép → {c['rows_tsv']}  | ghi kết luận: {c['write_review_to']}")
    for o in manifest["other"]:
        print(f"① ② ③ ④ phần {o['part']}: {o['rows']} dòng {o['by_section']} → {o['file']}  | ghi kết luận: {o['write_review_to']}")
    for face, pg in manifest["pages"].items():
        print(f"trang {face}: {pg['width_pt']}x{pg['height_pt']}pt | {pg['full']} | 9 mảnh {face}_rXcY.png | chữ: {pg['lines_tsv']}")


def cmd_clip(args):
    import fitz
    pdf, x0, y0, x1, y1, out = args[0], float(args[1]), float(args[2]), float(args[3]), float(args[4]), args[5]
    dpi = int(args[6]) if len(args) > 6 else 170
    p = fitz.open(pdf)[0]
    p.get_pixmap(clip=fitz.Rect(x0, y0, x1, y1) & p.rect, dpi=dpi).save(out)
    print(out)


def cmd_find(args):
    job, words = args[0], args[1:]
    for path in sorted(glob.glob(os.path.join(job, "内部データ", "ai", "pages", "*_lines.tsv"))):
        face = os.path.basename(path).split("_lines")[0]
        for line in open(path, encoding="utf-8"):
            if any(w in line for w in words):
                print(face + "\t" + line.rstrip("\n"))


def cmd_merge(args):
    job = args[0]
    d = load(job)
    known = {f["finding_id"]: f for f in d["findings"]}
    merged, seen, problems = [], {}, []
    # `review-fix*.json` (AI chính sửa / bổ sung) đọc trước và được ưu tiên hơn kết luận cùng dòng của AI phụ.
    files = sorted(glob.glob(os.path.join(job, "内部データ", "ai", "review-*.json")), key=lambda q: (not os.path.basename(q).startswith("review-fix"), q))
    for path in files:
        try:
            part = json.load(open(path, encoding="utf-8"))
            rows = part["reviews"] if isinstance(part, dict) else part
        except Exception as e:  # noqa: BLE001
            problems.append(f"không đọc được {path}: {e}")
            continue
        verdicts = {}
        for r in rows:
            fid = r.get("finding_id")
            if fid not in known:
                problems.append(f"{os.path.basename(path)}: finding_id lạ {fid}")
            elif fid in seen and seen[fid].startswith("review-fix"):
                continue
            elif fid in seen:
                problems.append(f"{os.path.basename(path)}: {fid} đã có trong {seen[fid]}")
            else:
                seen[fid] = os.path.basename(path); merged.append(r)
                verdicts[r.get("verdict")] = verdicts.get(r.get("verdict"), 0) + 1
        print(f"{os.path.basename(path)}: {len(rows)} kết luận {verdicts}")
    missing = [fid for fid, f in known.items() if fid not in seen and f["business_section"] in SECTION_NO and not (f.get("hint") or {}).get("derived_from")]
    out = os.path.join(job, "ai-review.json")
    json.dump({"reviews": merged}, open(out, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print(f"đã ghi {out}: {len(merged)} kết luận")
    by = {}
    for fid in missing:
        by.setdefault(SECTION_NO[known[fid]["business_section"]], []).append(fid)
    print("chưa có kết luận:", {k: len(v) for k, v in by.items()} or "không")
    for k, v in by.items():
        print(f"  {k}: " + " ".join(v))
    for p in problems:
        print("LỖI:", p)
    if problems:
        raise SystemExit(1)


if __name__ == "__main__":
    cmds = {"prepare": cmd_prepare, "clip": cmd_clip, "find": cmd_find, "merge": cmd_merge}
    if len(sys.argv) < 3 or sys.argv[1] not in cmds:
        raise SystemExit(__doc__)
    cmds[sys.argv[1]](sys.argv[2:])
