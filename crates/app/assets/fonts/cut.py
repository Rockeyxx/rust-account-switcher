"""Cuts the two fonts of the window to the weights it uses: python3 cut.py <folder for the downloads>

Needs fontTools 4.69. The sources are pinned, so the same files come out every time.
"""
import hashlib
import sys
import urllib.request
from pathlib import Path

from fontTools.subset import Options, Subsetter
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

RAW = "https://raw.githubusercontent.com"
ARCHIVO = (
    f"{RAW}/Omnibus-Type/Archivo/211127690e8ff106c36c935f7e5e697114cff103/fonts/variable/Archivo%5Bwdth%2Cwght%5D.ttf",
    "664bbeb10522dac35c174a3860aaecad7b1ad3a0fc8b0d26888e26c824ec556d",
)
DOTO = (
    f"{RAW}/oliverlalan/Doto/1c587f2eed62cb257055540ac2a15f356070414f/fonts/variable/Doto%5BROND%2Cwght%5D.ttf",
    "6f4fe7d37853b91df3698daa84cde2dbe1c9695d88c986e6510134910337d426",
)
OUT = Path(__file__).resolve().parent


def download(source, folder):
    address, checksum = source
    file = folder / (checksum[:16] + ".ttf")
    if not file.exists():
        with urllib.request.urlopen(address) as answer:
            file.write_bytes(answer.read())
    assert hashlib.sha256(file.read_bytes()).hexdigest() == checksum, file
    return file


def even_digits(font):
    """Makes the digits of equal width the normal ones, so that counting numbers do not jump."""
    table = font["GSUB"].table
    lookups = {i for record in table.FeatureList.FeatureRecord if record.FeatureTag == "tnum" for i in record.Feature.LookupListIndex}
    swap = {}
    for i in lookups:
        for part in table.LookupList.Lookup[i].SubTable:
            swap.update(getattr(part, "ExtSubTable", part).mapping)
    digits = {}
    for letters in font["cmap"].tables:
        for code in range(ord("0"), ord("9") + 1):
            if code in letters.cmap:
                letters.cmap[code] = swap.get(letters.cmap[code], letters.cmap[code])
                digits[code] = letters.cmap[code]
    assert len({font["hmtx"][name][0] for name in digits.values()}) == 1


def cut(source, family, weight, axes, leave_out=""):
    font = instantiateVariableFont(TTFont(source), {"wght": weight, **axes})
    if family == "Archivo":
        even_digits(font)
    options = Options()
    options.layout_features = ["ccmp", "kern", "liga", "locl", "mark", "mkmk"]
    options.name_IDs = [0, 1, 2, 3, 4, 5, 6, 13, 14]
    options.hinting = False
    subsetter = Subsetter(options)
    subsetter.populate(unicodes=set(font.getBestCmap()) - {ord(c) for c in leave_out})
    subsetter.subset(font)
    # All weights share one family name, and the weight class tells them apart.
    font["OS/2"].usWeightClass = weight
    names = font["name"]
    for number, text in ((1, family), (2, "Regular"), (4, f"{family} {weight}"), (6, f"{family}-{weight}")):
        names.setName(text, number, 3, 1, 0x409)
    font["head"].modified = font["head"].created
    font.recalcTimestamp = False
    file = OUT / f"{family}-{weight}.ttf"
    font.save(file)
    print(file.name, file.stat().st_size, "bytes,", len(font.getBestCmap()), "characters")


folder = Path(sys.argv[1])
archivo, doto = download(ARCHIVO, folder), download(DOTO, folder)
for weight in (450, 550, 600, 640):
    cut(archivo, "Archivo", weight, {"wdth": 100})
# Doto's full stop looks like a comma. Without it, another font draws that one character.
cut(doto, "Doto", 900, {"ROND": 0}, leave_out=".")
