import struct
import sys
import zlib

SIZE = 1024
SAMPLES = ((0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75))
ORANGE = (233, 84, 32)
DEEP = (176, 52, 14)
WHITE = (255, 255, 255)
CX, RX, RY = 512, 250, 84
TOP, BOTTOM = 300, 720
BANDS = (440, 580)
BAND = 26


def rounded_square(x, y, margin=64, radius=200):
    lo, hi = margin, SIZE - margin
    if not (lo <= x <= hi and lo <= y <= hi):
        return False
    cx = min(max(x, lo + radius), hi - radius)
    cy = min(max(y, lo + radius), hi - radius)
    return (x - cx) ** 2 + (y - cy) ** 2 <= radius ** 2


def in_ellipse(x, y, cy):
    return ((x - CX) / RX) ** 2 + ((y - cy) / RY) ** 2 <= 1


def cylinder(x, y):
    return in_ellipse(x, y, TOP) or in_ellipse(x, y, BOTTOM) or (CX - RX <= x <= CX + RX and TOP <= y <= BOTTOM)


def band(x, y):
    if not (CX - RX <= x <= CX + RX):
        return False
    for cy in BANDS:
        edge = cy + RY * (1 - ((x - CX) / RX) ** 2) ** 0.5
        if edge - BAND / 2 <= y <= edge + BAND / 2:
            return True
    return False


def top_rim(x, y):
    inner = ((x - CX) / (RX - 30)) ** 2 + ((y - TOP) / (RY - 22)) ** 2 <= 1
    return in_ellipse(x, y, TOP) and not inner


def colour(x, y):
    if not rounded_square(x, y):
        return None
    if cylinder(x, y):
        if band(x, y) or top_rim(x, y):
            return DEEP
        return WHITE
    return ORANGE


def render():
    rows = []
    for py in range(SIZE):
        row = bytearray([0])
        for px in range(SIZE):
            r = g = b = a = 0
            for dx, dy in SAMPLES:
                c = colour(px + dx, py + dy)
                if c is not None:
                    r += c[0]
                    g += c[1]
                    b += c[2]
                    a += 255
            n = len(SAMPLES)
            covered = a // 255
            if covered:
                row += bytes((r // covered, g // covered, b // covered, a // n))
            else:
                row += b"\x00\x00\x00\x00"
        rows.append(bytes(row))
    return b"".join(rows)


def chunk(kind, data):
    body = kind + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def main(path):
    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(render(), 9)) + chunk(b"IEND", b"")
    with open(path, "wb") as out:
        out.write(png)


if __name__ == "__main__":
    main(sys.argv[1])
