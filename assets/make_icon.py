from PIL import Image, ImageDraw

OUT = r"G:\Reverse\RSFV\assets\icon.ico"
PNG = r"G:\Reverse\RSFV\assets\icon.png"

SIZES = [16, 32, 48]
BG_TOP = (16, 20, 28)
BG_BOTTOM = (28, 38, 54)
INK = (102, 204, 255)
INK_SOFT = (52, 152, 219)
BAD = (255, 99, 99)


def glyph(draw, size, box):
    x0, y0, x1, y1 = box
    # Two overlapping document sheets, one shifted to read as a list.
    inset = max(1, round(size * 0.045))
    offset = max(1, round(size * 0.09))
    sheet_w = (x1 - x0) - offset * 2
    sheet_h = (y1 - y0) - offset * 2

    # Back sheet.
    draw.rounded_rectangle(
        [x0 + offset, y0 + offset, x0 + offset + sheet_w, y0 + offset + sheet_h],
        radius=max(1, round(size * 0.08)),
        fill=INK_SOFT,
    )

    # Front sheet.
    front = [x0, y0, x0 + sheet_w, y0 + sheet_h]
    draw.rounded_rectangle(
        front, radius=max(1, round(size * 0.08)), fill=(242, 246, 252)
    )

    # Three lines with a leading check mark.
    line_h = max(1, round(size * 0.035))
    gap = max(1, round(sheet_h * 0.16))
    row_y = y0 + round(sheet_h * 0.24)
    check_w = max(1, round(size * 0.10))
    text_x = x0 + check_w + round(size * 0.10)
    text_right = x0 + sheet_w - round(size * 0.10)

    for i in range(3):
        # Check mark.
        cy = row_y + i * gap
        draw.line(
            [
                (x0 + round(size * 0.10), cy),
                (x0 + round(size * 0.15), cy + check_w // 2),
                (x0 + round(size * 0.24), cy - check_w // 2),
            ],
            fill=INK_SOFT,
            width=max(1, round(size * 0.045)),
        )
        # Text line, shorter on the last row.
        right = text_right if i < 2 else text_right - round(sheet_w * 0.22)
        draw.rounded_rectangle(
            [text_x, cy - line_h // 2, right, cy + line_h // 2],
            radius=max(0, line_h // 2),
            fill=(96, 112, 136),
        )

    # Small red dot at the bottom-right of the front sheet.
    dot = max(1, round(size * 0.10))
    draw.ellipse(
        [
            front[2] - dot - round(size * 0.10),
            front[3] - dot - round(size * 0.10),
            front[2] - round(size * 0.10),
            front[3] - round(size * 0.10),
        ],
        fill=BAD,
    )


def make(size):
    # Supersample for clean edges, then downscale.
    scale = 4 if size <= 64 else 2
    canvas = size * scale
    image = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)

    # Vertical gradient inside a rounded square.
    radius = max(2, round(canvas * 0.22))
    for y in range(canvas):
        t = y / max(1, canvas - 1)
        color = tuple(
            round(BG_TOP[i] + (BG_BOTTOM[i] - BG_TOP[i]) * t) for i in range(3)
        )
        draw.line([(0, y), (canvas, y)], fill=(*color, 255))

    # Mask the gradient to the rounded square.
    mask = Image.new("L", (canvas, canvas), 0)
    mask_draw = ImageDraw.Draw(mask)
    mask_draw.rounded_rectangle([0, 0, canvas - 1, canvas - 1], radius=radius, fill=255)
    image.putalpha(mask)

    glyph(draw, canvas, (round(canvas * 0.20), round(canvas * 0.18), round(canvas * 0.80), round(canvas * 0.82)))
    image = image.resize((size, size), Image.LANCZOS)
    return image


def main():
    import os

    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    images = [make(size) for size in SIZES]
    images[-1].save(PNG, format="PNG")
    images[-1].save(
        OUT,
        format="ICO",
        sizes=[(size, size) for size in SIZES],
        append_images=images[:-1],
    )
    print("wrote", OUT, os.path.getsize(OUT), "bytes")


if __name__ == "__main__":
    main()