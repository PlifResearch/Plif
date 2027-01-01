import pathlib
import struct
import subprocess
import tempfile
import zlib

GLYPHS = [
    "█████▄       ",
    "██  ██       ",
    "█████▀       ",
    "██           ",
    "██       ◢◤  ",
]
COLUMNS = 11
ROWS = len(GLYPHS)
BACKGROUND = (18, 19, 20)
ACCENT = (143, 179, 217)
SAMPLES = 4


def inside(glyph, x, y):
    if glyph == "█":
        return True
    if glyph == "▄":
        return y >= 0.5
    if glyph == "▀":
        return y < 0.5
    if glyph == "◢":
        return x + y >= 1
    if glyph == "◤":
        return x + y <= 1
    return False


def pixel(u, v):
    radius = 0.22
    dx = max(radius - u, u - (1 - radius), 0)
    dy = max(radius - v, v - (1 - radius), 0)
    if dx * dx + dy * dy > radius * radius:
        return None
    cell_width = 0.66 / COLUMNS
    cell_height = cell_width * 2
    left = (1 - cell_width * COLUMNS) / 2
    top = (1 - cell_height * ROWS) / 2
    column = (u - left) / cell_width
    row = (v - top) / cell_height
    if 0 <= column < COLUMNS and 0 <= row < ROWS:
        glyph = GLYPHS[int(row)][int(column)]
        if inside(glyph, column % 1, row % 1):
            return ACCENT
    return BACKGROUND


def png(size):
    rows = bytearray()
    for py in range(size):
        rows.append(0)
        for px in range(size):
            found = [
                pixel((px + (i + 0.5) / SAMPLES) / size, (py + (j + 0.5) / SAMPLES) / size)
                for i in range(SAMPLES)
                for j in range(SAMPLES)
            ]
            solid = [color for color in found if color]
            if solid:
                rows.extend(round(sum(c[k] for c in solid) / len(solid)) for k in range(3))
                rows.append(round(255 * len(solid) / len(found)))
            else:
                rows.extend((0, 0, 0, 0))

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
        + chunk(b"IEND", b"")
    )


def main():
    target = pathlib.Path(__file__).resolve().parent
    images = {size: png(size) for size in (16, 32, 48, 64, 128, 256, 512, 1024)}
    for name, size in (("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256), ("icon.png", 512)):
        (target / name).write_bytes(images[size])
    entries = ((b"ic11", 32), (b"ic12", 64), (b"ic07", 128), (b"ic13", 256), (b"ic08", 256), (b"ic14", 512), (b"ic09", 512), (b"ic10", 1024))
    body = b"".join(kind + struct.pack(">I", len(images[size]) + 8) + images[size] for kind, size in entries)
    (target / "icon.icns").write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)
    with tempfile.TemporaryDirectory() as scratch:
        sources = []
        for size in (16, 32, 48, 64, 256):
            source = pathlib.Path(scratch) / f"{size}.png"
            source.write_bytes(images[size])
            sources.append(str(source))
        subprocess.run(["magick", *sources, str(target / "icon.ico")], check=True)


if __name__ == "__main__":
    main()
