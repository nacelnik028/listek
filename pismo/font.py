"""Z vyplněné a vyfocené šablony udělá písmo pro Lístek.

    python font.py strana1.jpg strana2.jpg      # moje.ttf a moje-tucne.ttf

Na pořadí ani natočení fotek nezáleží, stránky se poznají podle značek
v rozích. Potřebuje opencv-contrib-python-headless, numpy, fonttools a pymupdf.
"""

import sys
from pathlib import Path

import cv2
import numpy as np
import pymupdf
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.misc.timeTools import timestampNow
from fontTools.pens.ttGlyphPen import TTGlyphPen

import sablona as s

# Narovnaná stránka a jemnější mřížka pro obrysy, v bodech na milimetr.
PX = 20
FINE = 40
EM = 2000
# Výška malých písmen a rozměry řádku jako u Segoe Print, kterým appka píše
# teď. Linky, fixy i kroužky tak sednou beze změny.
XHEIGHT = 0.5
ASCENT, DESCENT = 1.2476, 0.4951
# Tenčí tah se na obrazovce ztrácí. Tloušťky jsou v dílech výšky písma.
THIN = 0.068
BOLDER = 0.034
SPACE = 0.30

SAME = {"…": None, "−": "–", "‑": "-", "‘": "'", "’": "'", "‚": ",", "”": "“"}


def read_images(path):
    if path.suffix.lower() == ".pdf":
        for page in pymupdf.open(path):
            pix = page.get_pixmap(dpi=400, alpha=False)
            yield cv2.cvtColor(np.frombuffer(pix.samples, np.uint8).reshape(pix.h, pix.w, 3), cv2.COLOR_RGB2BGR)
        return
    # imread si na Windows neporadí s háčky v cestě.
    image = cv2.imdecode(np.fromfile(path, np.uint8), cv2.IMREAD_COLOR)
    if image is None:
        sys.exit(f"{path.name}: tohle není obrázek, který umím přečíst")
    yield image


def straighten(image, name):
    """Číslo stránky a její narovnaný červený kanál."""
    detector = cv2.aruco.ArucoDetector(cv2.aruco.getPredefinedDictionary(s.DICTIONARY))
    detector.setDetectorParameters(refine(detector.getDetectorParameters()))
    corners, ids, _ = detector.detectMarkers(cv2.cvtColor(image, cv2.COLOR_BGR2GRAY))
    found = {} if ids is None else {int(i): c.reshape(4, 2) for i, c in zip(ids.ravel(), corners)}
    pages = {i // 4 for i in found if i // 4 < len(s.PAGES)}
    page = next((p for p in pages if all(p * 4 + k in found for k in range(4))), None)
    if page is None:
        sys.exit(f"{name}: nevidím všechny čtyři černé značky v rozích (našel jsem {len(found)})")
    seen = np.concatenate([found[page * 4 + k] for k in range(4)])
    m = s.MARKER
    real = np.float32([(x + dx, y + dy) for x, y in s.MARKERS for dx, dy in ((0, 0), (m, 0), (m, m), (0, m))])
    matrix, _ = cv2.findHomography(seen, real * PX)
    miss = np.abs(cv2.perspectiveTransform(seen[None], matrix)[0] / PX - real).max()
    if miss > 0.6:
        print(f"{name}: papír je asi zvlněný, značky nesedí o {miss:.1f} mm")
    size = (round(s.PAGE[0] * PX), round(s.PAGE[1] * PX))
    return page, cv2.warpPerspective(image[:, :, 2], matrix, size, flags=cv2.INTER_CUBIC, borderValue=255)


def refine(parameters):
    parameters.cornerRefinementMethod = cv2.aruco.CORNER_REFINE_SUBPIX
    return parameters


def ink_of(red):
    """Kde je inkoust: 0 papír, 1 nejtmavší tah. Stín přes papír nevadí."""
    small = cv2.resize(red, None, fx=0.1, fy=0.1, interpolation=cv2.INTER_AREA)
    paper = cv2.GaussianBlur(cv2.morphologyEx(small, cv2.MORPH_CLOSE, np.ones((21, 21))), (0, 0), 8)
    paper = cv2.resize(paper, red.shape[::-1], interpolation=cv2.INTER_LINEAR).astype(np.float32)
    return np.clip(1 - red / np.maximum(paper, 1), 0, 1)


def letters_of(page, red):
    """Vyplněná políčka: (znak, varianta) a maska tahů s počátkem na účaří."""
    chars = s.PAGES[page]
    ink = ink_of(red)
    x0, y0 = (round(v * PX) for v in s.GRID)
    grid = np.zeros_like(ink)
    area = np.s_[y0 - PX : y0 + round(s.ROWS * s.CELL[1] * PX) + PX, x0 - PX : x0 + round(s.COLUMNS * s.CELL[0] * PX) + PX]
    grid[area] = ink[area]
    strokes = grid[grid > 0.3]
    if strokes.size < 1000:
        return {}
    full = np.percentile(strokes, 80)
    mask = (cv2.GaussianBlur(grid, (0, 0), 1) > full * 0.5).astype(np.uint8)

    count, labels, stats, centers = cv2.connectedComponentsWithStats(mask, connectivity=8)
    cells, printed = {}, {}
    for n in range(1, count):
        left, top, width, height, size = stats[n]
        if size < 0.1 * PX * PX:
            continue
        column = int((centers[n][0] / PX - s.GRID[0]) // s.CELL[0])
        row = int((centers[n][1] / PX - s.GRID[1]) // s.CELL[1])
        index = row * s.COLUMNS + column
        if not (0 <= column < s.COLUMNS and 0 <= index < len(chars)):
            continue
        x, y = s.cell(index)
        if left / PX > x + 0.5 and (left + width) / PX < x + 6 and top / PX > y + 0.5 and (top + height) / PX < y + s.LABEL:
            box = np.s_[top : top + height, left : left + width]
            printed[index, n] = np.median(grid[box][labels[box] == n]) / full
        cells.setdefault(index, []).append(n)
    # Na černobílém tisku nezmizí popisky v rozích políček. Poznají se podle
    # toho, že jsou světlejší než pero, nebo že jsou skoro všude. Háček do
    # toho místa zajede jen občas a je tmavý.
    everywhere = len({i for i, _ in printed}) > len(chars) * 0.4
    for (index, n), dark in printed.items():
        if everywhere or dark < 0.75:
            cells[index].remove(n)

    out = {}
    for index, parts in cells.items():
        if not parts:
            continue
        pad = round(1.5 * PX)
        box = stats[parts]
        left, top = box[:, 0].min() - pad, box[:, 1].min() - pad
        right, bottom = (box[:, 0] + box[:, 2]).max() + pad, (box[:, 1] + box[:, 3]).max() + pad
        region = np.s_[max(top, 0) : bottom, max(left, 0) : right]
        own = np.isin(labels[region], parts).astype(np.uint8)
        # Jen vlastní tahy, ale i s jejich šedými okraji, aby byl obrys hladký.
        near = cv2.dilate(own, np.ones((5, 5), np.uint8))
        shade = cv2.GaussianBlur(grid[region] * near, (0, 0), 0.8)
        fine = cv2.resize(shade, None, fx=FINE / PX, fy=FINE / PX, interpolation=cv2.INTER_CUBIC)
        peak = np.percentile(shade[own > 0], 80)
        x, y = s.cell(index)
        origin = (max(left, 0) / PX - x, y + s.BASELINE - max(top, 0) / PX)
        out[chars[index]] = (fine > peak * 0.5).astype(np.uint8), origin
    return out


def distance(mask):
    """Vzdálenost od okraje tahu v milimetrech, uvnitř kladná."""
    inside = cv2.distanceTransform(mask, cv2.DIST_L2, 5)
    outside = cv2.distanceTransform(1 - mask, cv2.DIST_L2, 5)
    return cv2.GaussianBlur(inside - outside, (0, 0), 1.5) / FINE


def stroke_width(mask):
    """Tloušťka čáry: plocha děleno poloviční obvod."""
    contours, _ = cv2.findContours(mask, cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
    return 2 * mask.sum() / sum(cv2.arcLength(c, True) for c in contours) / FINE


def outlines(field, origin, grow):
    """Hladké obrysy v milimetrech od účaří, nahoru kladně."""
    mask = (field > -grow).astype(np.uint8)
    contours, tree = cv2.findContours(mask, cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
    out = []
    for contour, (_, _, _, parent) in zip(contours, tree[0] if contours else []):
        points = contour[:, 0].astype(np.float64)
        if cv2.contourArea(contour) < 0.05 * FINE * FINE:
            continue
        points = resample(points, 0.05 * FINE)
        points = resample(smooth(points, 2.2), 0.3 * FINE)
        points = np.stack([(points[:, 0] + 0.5) / FINE + origin[0], origin[1] - (points[:, 1] + 0.5) / FINE], 1)
        x, y = points.T
        clockwise = np.sum(x * np.roll(y, -1) - np.roll(x, -1) * y) < 0
        out.append(points if clockwise == (parent < 0) else points[::-1])
    return out


def resample(points, step):
    closed = np.vstack([points, points[:1]])
    along = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(closed, axis=0).T))])
    at = np.linspace(0, along[-1], max(round(along[-1] / step), 8), endpoint=False)
    return np.stack([np.interp(at, along, closed[:, i]) for i in (0, 1)], 1)


def smooth(points, sigma):
    reach = int(sigma * 4)
    kernel = np.exp(-0.5 * (np.arange(-reach, reach + 1) / sigma) ** 2)
    kernel /= kernel.sum()
    around = np.take(points, np.arange(-reach, len(points) + reach), axis=0, mode="wrap")
    return np.stack([np.convolve(around[:, i], kernel, "valid") for i in (0, 1)], 1)


def bearings(contours):
    """Místo vlevo a vpravo. Kulatá a šikmá písmena se k sousedům přisunou."""
    points = np.vstack(contours)
    left, right = points[:, 0].min(), points[:, 0].max()
    edges = []
    for level in np.linspace(0.05, 0.95, 10) * XHEIGHT * EM:
        near = points[np.abs(points[:, 1] - level) < 0.03 * EM]
        if len(near):
            edges.append((near[:, 0].min() - left, right - near[:, 0].max()))
    if len(edges) < 5:
        return 0.05 * EM, 0.05 * EM
    gaps = np.minimum(edges, 0.16 * EM).mean(axis=0)
    return tuple(np.maximum(0.062 * EM - 0.55 * gaps, -0.02 * EM))


def name_of(char, variant=0):
    return f"uni{ord(char):04X}" + (".alt" if variant else "")


def glyph_of(contours, shift):
    pen = TTGlyphPen(None)
    for points in contours:
        # Body jsou řídicí, křivka mezi nimi prochází sama. Jeden na křivce
        # obrys začíná, prázdný začátek neumí každý program.
        points = points + (shift, 0)
        start = (points[-1] + points[0]) / 2
        pen.moveTo(tuple(np.round(start).astype(int)))
        pen.qCurveTo(*(tuple(p) for p in np.round(points).astype(int)), tuple(np.round(start).astype(int)))
        pen.closePath()
    return pen.glyph()


def alternate(letters):
    """Stejné písmeno blízko za sebou se pokaždé vezme z druhého políčka."""
    both = [c for c in s.LOWER if (c, 0) in letters and (c, 1) in letters]
    if not both:
        return ""
    every = " ".join(name_of(c, v) for c, v in letters)
    rules = []
    for c in both:
        first, second = name_of(c), name_of(c, 1)
        for between in range(5):
            gap = "@VSE " * between
            rules.append(f"ignore sub {second} {gap}{first}';")
            rules.append(f"sub {first} {gap}{first}' by {second};")
    lines = "\n".join(rules)
    return (
        "languagesystem DFLT dflt;\nlanguagesystem latn dflt;\n"
        f"@VSE = [{every}];\nfeature calt {{\n{lines}\n}} calt;\n"
    )


def build(letters, scale, grow, bold, target):
    glyphs, metrics, cmap = {}, {}, {}

    def add(name, contours):
        if contours:
            before, after = bearings(contours)
            points = np.vstack(contours)
            glyphs[name] = glyph_of(contours, before - points[:, 0].min())
            metrics[name] = (round(np.ptp(points[:, 0]) + before + after), round(before))
        else:
            glyphs[name] = TTGlyphPen(None).glyph()
            metrics[name] = (round(SPACE * EM), 0)

    add(".notdef", [])
    add("space", [])
    cmap.update({0x20: "space", 0xA0: "space"})
    shapes = {}
    for (char, variant), (field, origin) in letters.items():
        shapes[char, variant] = [c * scale for c in outlines(field, origin, grow)]
        add(name_of(char, variant), shapes[char, variant])
        if not variant:
            cmap[ord(char)] = name_of(char)
    if (".", 0) in shapes:
        dot = shapes[".", 0]
        step = np.ptp(np.vstack(dot)[:, 0]) + 0.11 * EM
        add(name_of("…"), [c + (i * step, 0) for i in range(3) for c in dot])
        cmap[ord("…")] = name_of("…")
    for char, other in SAME.items():
        if other and ord(other) in cmap:
            cmap[ord(char)] = cmap[ord(other)]

    style = "Bold" if bold else "Regular"
    font = FontBuilder(EM, isTTF=True)
    font.setupGlyphOrder(list(glyphs))
    font.setupCharacterMap(cmap)
    font.setupGlyf(glyphs)
    font.setupHorizontalMetrics(metrics)
    up, down = round(ASCENT * EM), round(DESCENT * EM)
    font.setupHorizontalHeader(ascent=up, descent=-down)
    font.setupNameTable({
        "familyName": "Lístek moje", "styleName": style, "fullName": f"Lístek moje {style}",
        "uniqueFontIdentifier": f"ListekMoje-{style}", "psName": f"ListekMoje-{style}", "version": "Version 1.0",
    })
    font.setupOS2(
        sTypoAscender=up, sTypoDescender=-down, sTypoLineGap=0, usWinAscent=up, usWinDescent=down,
        sxHeight=round(XHEIGHT * EM), sCapHeight=round(0.68 * EM),
        usWeightClass=700 if bold else 400, fsSelection=0x20 if bold else 0x40,
    )
    now = timestampNow()
    font.setupHead(unitsPerEm=EM, macStyle=int(bold), created=now, modified=now)
    font.setupPost()
    if rules := alternate(letters):
        addOpenTypeFeaturesFromString(font.font, rules)
    font.save(target)


def main(paths, folder):
    letters = {}
    for path in paths:
        for image in read_images(path):
            page, red = straighten(image, path.name)
            found = letters_of(page, red)
            print(f"{path.name}: strana {page + 1}, {len(found)} z {len(s.PAGES[page])} políček")
            letters.update(found)
    if not letters:
        sys.exit("Šablona je prázdná.")
    # Kdo vyplnil jen druhé ze dvou políček, má vyplněné písmeno.
    for char in s.LOWER:
        if (char, 0) not in letters and (char, 1) in letters:
            letters[char, 0] = letters.pop((char, 1))

    tall = []
    for char in "aceomnrsuvxz":
        for variant in (0, 1):
            if (char, variant) in letters:
                mask, origin = letters[char, variant]
                tall.append(origin[1] - np.flatnonzero(mask.any(axis=1))[0] / FINE)
    xheight = float(np.median(tall)) if tall else s.BASELINE - s.XHEIGHT
    scale = XHEIGHT * EM / xheight
    width = float(np.median([stroke_width(m) for (c, _), (m, _) in letters.items() if c.isalpha()] or [0.7]))
    # V milimetrech na papíře, na každou stranu tahu.
    thicken = max(THIN * EM / scale - width, 0) / 2
    print(f"malá písmena {xheight:.1f} mm, tah {width:.2f} mm" + (f", zesílen o {2 * thicken:.2f} mm" if thicken else ""))
    missing = [c for c in dict.fromkeys(c for page in s.PAGES for c, _ in page) if (c, 0) not in letters]
    if missing:
        print("chybí:", " ".join(missing))

    fields = {key: (distance(mask), origin) for key, (mask, origin) in letters.items()}
    build(fields, scale, thicken, False, folder / "moje.ttf")
    build(fields, scale, thicken + BOLDER * EM / scale / 2, True, folder / "moje-tucne.ttf")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main([Path(p) for p in sys.argv[1:]], Path(__file__).parent)
