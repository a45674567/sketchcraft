"""Optional independent format checks. Run before and after tests/formats.cjs."""
from pathlib import Path
import io
import sys
import zipfile
import xml.etree.ElementTree as ET

import ezdxf
from PIL import Image
from reportlab.pdfgen.canvas import Canvas

folder = Path("build")
folder.mkdir(exist_ok=True)


def fixtures():
    page = Canvas(str(folder / "external.pdf"), pagesize=(96, 64))
    for rgb in [(1, 0, 0), (0, 0, 1)]:
        page.setFillColorRGB(*rgb)
        page.rect(0, 0, 96, 64, stroke=0, fill=1)
        page.showPage()
    page.save()

    photo = Image.new("RGBA", (120, 80), (35, 89, 195, 190))
    photo.save(folder / "external.tif", compression="tiff_lzw")
    photo.save(folder / "external.tga", compression="tga_rle")
    photo.convert("P", palette=Image.Palette.ADAPTIVE).save(folder / "indexed.tif")
    buf = io.BytesIO()
    photo.save(buf, "PNG")
    with zipfile.ZipFile(folder / "external.ora", "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("mimetype", "image/openraster", compress_type=zipfile.ZIP_STORED)
        z.writestr("stack.xml", '<image w="140" h="96"><stack>'
                   '<layer name="Ocean" x="15" y="10" opacity="0.5" '
                   'src="data/blue.png"/></stack></image>')
        z.writestr("data/blue.png", buf.getvalue())
    with zipfile.ZipFile(folder / "external.kra", "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("mimetype", "application/x-krita", compress_type=zipfile.ZIP_STORED)
        z.writestr("mergedimage.png", buf.getvalue())
    drawing = ezdxf.new("R2010")
    model = drawing.modelspace()
    model.add_line((0, 0), (30, 10))
    model.add_circle((20, 50), 10)
    model.add_lwpolyline([(30, 40), (50, 60), (70, 35)], close=True)
    drawing.saveas(folder / "external.dxf")


def verify():
    import fitz

    for path in folder.glob("roundtrip-*.*"):
        if path.suffix == ".ora":
            with zipfile.ZipFile(path) as z:
                assert z.testzip() is None
                assert z.namelist()[0] == "mimetype"
                layers = ET.fromstring(z.read("stack.xml")).findall("stack/layer")
                assert layers[1].get("name") == "Ink & 水"
                image = Image.open(io.BytesIO(z.read("mergedimage.png")))
        elif path.suffix == ".pdf":
            with fitz.open(path) as pdf:
                assert len(pdf) == 1
                page = pdf[0].get_pixmap(dpi=144)
                image = Image.frombytes("RGB", (page.width, page.height), page.samples)
        else:
            image = Image.open(path)
        assert image.size == (127, 83), path
        r, g, b = image.convert("RGB").getpixel((25, 25))
        assert r > 222 and max(g, b) < 70, path
        print(path, "OK")
    drawing = ezdxf.readfile(folder / "roundtrip.dxf")
    assert not drawing.audit().has_errors
    assert len(drawing.modelspace().query("POLYLINE")) == 1
    print("DXF OK")


if __name__ == "__main__":
    if "--verify" in sys.argv:
        verify()
    else:
        fixtures()
