"""Šablona pro vlastní písmo: rozvržení stránek a jejich PDF.

Všechny míry jsou v milimetrech od levého horního rohu stránky A4.
Stejné rozvržení čte `font.py`, takže po vytištění šablony se tu nesmí
nic posunout, jinak vyplněné papíry přestanou sedět.

    python sablona.py        # vytvoří sablona.pdf
"""

from pathlib import Path

import cv2
import pymupdf

PAGE = (210.0, 297.0)
COLUMNS, ROWS = 10, 9
CELL = (18.4, 27.0)
GRID = (13.0, 30.0)
# Od horní hrany políčka. Nad LABEL je jen popisek.
LABEL = 5.6
XHEIGHT = 14.0
BASELINE = 19.0

MARKER = 10.0
MARKERS = [(13.0, 12.0), (187.0, 12.0), (187.0, 277.0), (13.0, 277.0)]
DICTIONARY = cv2.aruco.DICT_4X4_50

LOWER = "aábcčdďeéěfghiíjklmnňoópqrřsštťuúůvwxyýzž"
SIGNS = ".,:;!?-–()„“'\"/\\+=×<>%&@#*_€$°§~|[]{}^→"
# Malá písmena jsou dvakrát vedle sebe, ve fontu se pak střídají.
PAGES = [
    [(c, variant) for c in LOWER for variant in (0, 1)],
    [(c, 0) for c in LOWER.upper() + "0123456789" + SIGNS],
]


def cell(index):
    """Levý horní roh políčka."""
    row, column = divmod(index, COLUMNS)
    return GRID[0] + column * CELL[0], GRID[1] + row * CELL[1]


# Předtisk má plnou červenou složku, takže v červeném kanálu fotky zmizí
# a zůstane jen inkoust.
LINE = (1.0, 0.72, 0.72)
FAINT = (1.0, 0.76, 0.76)
TEXT = (1.0, 0.36, 0.36)
BLACK = (0.15, 0.15, 0.15)

HELP = [
    [
        "Do každého políčka napiš znak z jeho rohu. Stojí na plné čáře, malá písmena jako a, e, o",
        "sahají k čárkované. Každé písmeno je tu dvakrát, napiš ho pokaždé trochu jinak.",
    ],
    [
        "Piš stejně velká písmena i stejným perem jako na první straně. Pomlčky jsou dvě: krátká - a dlouhá –.",
        "Který znak nechceš, nech prázdný, appka si ho vezme z dosavadního písma.",
    ],
]
FOOT = [
    "Černá nebo tmavě modrá fixa či gelové pero, 0,7 mm a víc. Spletl ses? Vytiskni stranu znovu.",
    "Pak list naskenuj nebo vyfoť rovně shora, ať jsou vidět všechny čtyři černé značky.",
]


def draw():
    mm = 72 / 25.4
    doc = pymupdf.open()
    fonts = Path("C:/Windows/Fonts")
    plain, bold = (pymupdf.Font(fontfile=str(fonts / f)) for f in ("segoeui.ttf", "seguisb.ttf"))

    for number, chars in enumerate(PAGES):
        assert len(chars) <= COLUMNS * ROWS
        page = doc.new_page(width=PAGE[0] * mm, height=PAGE[1] * mm)

        def text(x, y, value, size, color=BLACK, font=plain):
            writer = pymupdf.TextWriter(page.rect, color=color)
            writer.append((x * mm, y * mm), value, font=font, fontsize=size)
            writer.write_text(page)

        def line(x0, y0, x1, y1, color, width=0.5, dashes=None):
            page.draw_line((x0 * mm, y0 * mm), (x1 * mm, y1 * mm), color=color, width=width, dashes=dashes)

        text(27, 15.5, f"Lístek: moje písmo, strana {number + 1} ze {len(PAGES)}", 12, font=bold)
        for i, row in enumerate(HELP[number]):
            text(27, 20.2 + i * 4.2, row, 8.6)
        for i, row in enumerate(FOOT):
            text(27, 281.3 + i * 4.4, row, 8.6)

        dictionary = cv2.aruco.getPredefinedDictionary(DICTIONARY)
        for corner, (x, y) in enumerate(MARKERS):
            # Šest polí na šířku i s černým okrajem.
            bits = cv2.aruco.generateImageMarker(dictionary, number * 4 + corner, 6, borderBits=1)
            shape = page.new_shape()
            side = MARKER / 6
            for r in range(6):
                for c in range(6):
                    if bits[r, c] == 0:
                        # Malý přesah, aby mezi poli neprosvítaly spáry.
                        shape.draw_rect(pymupdf.Rect(
                            (x + c * side) * mm, (y + r * side) * mm,
                            (x + (c + 1) * side) * mm + 0.05, (y + (r + 1) * side) * mm + 0.05,
                        ))
            shape.finish(color=None, fill=(0, 0, 0))
            shape.commit()

        for index, (char, _) in enumerate(chars):
            x, y = cell(index)
            page.draw_rect(
                pymupdf.Rect(x * mm, y * mm, (x + CELL[0]) * mm, (y + CELL[1]) * mm), color=LINE, width=0.5
            )
            line(x + 1, y + XHEIGHT, x + CELL[0] - 1, y + XHEIGHT, FAINT, dashes="[3 2] 0")
            line(x + 1, y + BASELINE, x + CELL[0] - 1, y + BASELINE, LINE, 0.9)
            text(x + 1.2, y + 4.2, char, 10 if char.isalnum() else 13, TEXT, bold)

    doc.set_metadata({"title": "Lístek: moje písmo"})
    doc.subset_fonts()
    return doc


if __name__ == "__main__":
    target = Path(__file__).with_name("sablona.pdf")
    draw().save(target, garbage=4, deflate=True)
    print(target)
