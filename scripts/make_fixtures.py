"""Write the tiny hand-made test PDFs in tests/fixtures (no dependencies)."""

from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "tests" / "fixtures"


def make_pdf(pages: list[str]) -> bytes:
    n = len(pages)
    objs = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        f"<< /Type /Pages /Count {n} /Kids [{' '.join(f'{4 + 2 * i} 0 R' for i in range(n))}] >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    ]
    for i, c in enumerate(pages):
        objs.append(
            f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {5 + 2 * i} 0 R >>"
        )
        objs.append(f"<< /Length {len(c)} >>\nstream\n{c}\nendstream")
    out = bytearray(b"%PDF-1.7\n")
    offsets = []
    for i, o in enumerate(objs):
        offsets.append(len(out))
        out += f"{i + 1} 0 obj\n{o}\nendobj\n".encode()
    xref = len(out)
    out += f"xref\n0 {len(objs) + 1}\n0000000000 65535 f \n".encode()
    for off in offsets:
        out += f"{off:010} 00000 n \n".encode()
    out += f"trailer\n<< /Size {len(objs) + 1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
    return bytes(out)


def make_damaged_objstm() -> bytes:
    """A file with a broken xref whose object stream header turns to garbage
    after its real entries, naming objects 2,859,647,208 and 992,728,313 the
    way a damaged deflate stream does. Recovery used to size its object table
    by the largest number and take gigabytes of memory."""
    content = "BT /F1 12 Tf 72 700 Td (Damaged but readable) Tj ET"
    members = [
        "<< /Type /Pages /Count 1 /Kids [4 0 R] >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    ]
    body = ""
    pairs = []
    for num, m in zip([2, 3], members):
        pairs.append(f"{num} {len(body)}")
        body += m + "\n"
    # garbage past the real entries: huge numbers, then offsets past the end
    pairs += ["2859647208 0", "992728313 0", "3226733 99999"]
    header = " ".join(pairs) + "\n"
    objstm = f"<< /Type /ObjStm /N {len(pairs)} /First {len(header)} /Length {len(header) + len(body)} >>\nstream\n{header}{body}\nendstream"
    objs = [
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (4, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 5 0 R >>"),
        (5, f"<< /Length {len(content)} >>\nstream\n{content}\nendstream"),
        (6, objstm),
    ]
    out = bytearray(b"%PDF-1.7\n")
    for num, o in objs:
        out += f"{num} 0 obj\n{o}\nendobj\n".encode()
    # no xref table, a startxref that points nowhere
    out += b"startxref\n999999\n%%EOF\n"
    return bytes(out)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "hello.pdf").write_bytes(
        make_pdf(
            [
                "BT /F1 12 Tf 72 700 Td (Hello world) Tj 0 -14 Td (Second line) Tj ET",
                "BT /F1 12 Tf 72 700 Td [(Kern)-20(ing) -300 (works)] TJ ET",
            ]
        )
    )
    print("wrote", OUT / "hello.pdf")
    (OUT / "damaged-objstm.pdf").write_bytes(make_damaged_objstm())
    print("wrote", OUT / "damaged-objstm.pdf")


if __name__ == "__main__":
    main()
