"""Render official Bookworm SVG into multi-size .ico, 64px PNG, and WiX wizard BMPs."""

from io import BytesIO
from pathlib import Path

from PIL import Image, ImageDraw
import resvg_py


def render_svg(svg_data: str, size: int) -> Image.Image:
    png_bytes = resvg_py.svg_to_bytes(svg_string=svg_data, width=size, height=size)
    return Image.open(BytesIO(png_bytes)).convert("RGBA")


def main() -> None:
    svg_path = Path("assets/bookworm.svg")
    svg_data = svg_path.read_text(encoding="utf-8")

    # Multi-size ICO (16..256) + 64px PNG for runtime window icon.
    sizes = [16, 24, 32, 48, 64, 128, 256]
    frames: list[Image.Image] = []
    for sz in sizes:
        img = render_svg(svg_data, sz)
        frames.append(img)
        if sz == 64:
            img.save("assets/bookworm-64.png", format="PNG")

    frames[-1].save(
        "assets/bookworm.ico",
        format="ICO",
        sizes=[(s, s) for s in sizes],
        append_images=frames[:-1],
    )

    # WiX top banner bitmap: 493 x 58 RGB BMP (white header with icon on the right).
    banner = Image.new("RGB", (493, 58), (255, 255, 255))
    draw = ImageDraw.Draw(banner)
    draw.line([(0, 57), (493, 57)], fill=(210, 218, 226), width=1)
    b_icon = render_svg(svg_data, 44)
    banner.paste(b_icon, (493 - 54, 7), mask=b_icon)
    banner.save("assets/wix-banner.bmp", format="BMP")

    # WiX welcome/finish dialog bitmap: 493 x 312 RGB BMP (colored left sidebar + icon).
    dialog = Image.new("RGB", (493, 312), (255, 255, 255))
    d_draw = ImageDraw.Draw(dialog)
    # Left panel matches Bookworm blue-slate palette (164px wide).
    for y in range(312):
        t = y / 311.0
        r = int(22 + t * 18)
        g = int(48 + t * 28)
        b = int(74 + t * 38)
        d_draw.line([(0, y), (163, y)], fill=(r, g, b))
    d_draw.line([(164, 0), (164, 312)], fill=(205, 215, 225), width=1)
    d_icon = render_svg(svg_data, 108)
    dialog.paste(d_icon, (28, 72), mask=d_icon)
    dialog.save("assets/wix-dialog.bmp", format="BMP")

    for p in [
        "assets/bookworm.ico",
        "assets/bookworm-64.png",
        "assets/wix-banner.bmp",
        "assets/wix-dialog.bmp",
    ]:
        print(f"Generated {p} ({Path(p).stat().st_size} B)")


if __name__ == "__main__":
    main()
