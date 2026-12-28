"""Google Sans FlexとNoto Sans JPを結合してAburio Sansを作る。

usage: python merge-fonts.py <Google Sans Flexのディレクトリ> <Noto Sans JPのディレクトリ>
"""

import sys
import tempfile
from pathlib import Path

from fontTools.merge import Merger
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.subset import Options, Subsetter
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.scaleUpem import scale_upem

FAMILY = "Aburio Sans"
OUT = Path(__file__).parent.parent / "assets" / "fonts"


def to_truetype(font):
    """結合できるようにCFFをglyfへ変換する"""
    order = font.getGlyphOrder()
    glyphs = font.getGlyphSet()
    glyf = newTable("glyf")
    glyf.glyphOrder = order
    glyf.glyphs = {}
    for name in order:
        pen = TTGlyphPen(None)
        glyphs[name].draw(Cu2QuPen(pen, max_err=1.0, reverse_direction=True))
        glyf.glyphs[name] = pen.glyph()
    font["glyf"] = glyf
    font["loca"] = newTable("loca")
    del font["CFF "]

    for name in order:
        glyph = glyf[name]
        glyph.recalcBounds(glyf)
        font["hmtx"][name] = (font["hmtx"][name][0], getattr(glyph, "xMin", 0))

    maxp = font["maxp"]
    maxp.tableVersion = 0x00010000
    maxp.maxZones = 1
    for attr in (
        "maxTwilightPoints",
        "maxStorage",
        "maxFunctionDefs",
        "maxInstructionDefs",
        "maxStackElements",
        "maxSizeOfInstructions",
        "maxComponentElements",
        "maxComponentDepth",
        "maxPoints",
        "maxContours",
        "maxCompositePoints",
        "maxCompositeContours",
    ):
        setattr(maxp, attr, 0)
    font["post"].formatType = 2.0
    font["post"].extraNames = []
    font["post"].mapping = {}
    font["head"].glyphDataFormat = 0
    font.sfntVersion = "\0\1\0\0"


def remove_overlap(japanese, latin):
    """重複する文字が残ると、和文の中の英数字が和文フォントの字形に置き換わる"""
    options = Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.glyph_names = True
    options.notdef_outline = True
    subsetter = Subsetter(options)
    subsetter.populate(unicodes=set(japanese.getBestCmap()) - set(latin.getBestCmap()))
    subsetter.subset(japanese)


def merge(latin_path, japanese_path, style, tmp):
    latin = TTFont(latin_path)
    japanese = TTFont(japanese_path)
    remove_overlap(japanese, latin)
    to_truetype(japanese)
    scale_upem(japanese, latin["head"].unitsPerEm)
    for tag in ("BASE", "DSIG", "VORG", "vhea", "vmtx"):
        if tag in japanese:
            del japanese[tag]
    if "prep" in latin:
        del latin["prep"]

    paths = [tmp / f"latin-{style}.ttf", tmp / f"japanese-{style}.ttf"]
    latin.save(paths[0])
    japanese.save(paths[1])
    font = Merger().merge([str(p) for p in paths])

    # 行の高さは欧文フォントに合わせる
    for tag, attrs in {
        "hhea": ("ascent", "descent", "lineGap"),
        "OS/2": (
            "sTypoAscender",
            "sTypoDescender",
            "sTypoLineGap",
            "usWinAscent",
            "usWinDescent",
        ),
    }.items():
        for attr in attrs:
            setattr(font[tag], attr, getattr(latin[tag], attr))

    copyright = "; ".join(f["name"].getDebugName(0) for f in (latin, japanese))
    names = {
        0: copyright,
        1: FAMILY,
        2: style,
        3: f"{FAMILY} {style}",
        4: f"{FAMILY} {style}",
        6: f"{FAMILY.replace(' ', '')}-{style}",
    }
    table = font["name"]
    table.names = [n for n in table.names if n.nameID not in {*names, 16, 17, 21, 22, 25}]
    for name_id, value in names.items():
        table.setName(value, name_id, 3, 1, 0x409)

    font.save(OUT / f"AburioSans-{style}.ttf")


def main():
    latin_dir, japanese_dir = map(Path, sys.argv[1:3])
    with tempfile.TemporaryDirectory() as tmp:
        for style in ("Regular", "Medium", "Bold"):
            merge(
                latin_dir / f"GoogleSansFlex-{style}.ttf",
                japanese_dir / f"NotoSansJP-{style}.otf",
                style,
                Path(tmp),
            )


if __name__ == "__main__":
    main()
