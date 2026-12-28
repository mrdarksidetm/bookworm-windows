"""Render official Bookworm SVG into multi-size Windows .ico and 64px PNG."""

from io import BytesIO
from pathlib import Path

from PIL import Image
import resvg_py


def main() -> None:
    svg_path = Path("assets/bookworm.svg")
    svg_data = svg_path.read_text(encoding="utf-8")

    sizes = [16, 24, 32, 48, 64, 128, 256]
    frames: list[Image.Image] = []
    for sz in sizes:
        png_bytes = resvg_py.svg_to_bytes(svg_string=svg_data, width=sz, height=sz)
        img = Image.open(BytesIO(png_bytes)).convert("RGBA")
        frames.append(img)
        if sz == 64:
            img.save("assets/bookworm-64.png", format="PNG")

    frames[-1].save(
        "assets/bookworm.ico",
        format="ICO",
        sizes=[(s, s) for s in sizes],
        append_images=frames[:-1],
    )
    print(f"Generated assets/bookworm.ico ({Path('assets/bookworm.ico').stat().st_size} B)")
    print(f"Generated assets/bookworm-64.png ({Path('assets/bookworm-64.png').stat().st_size} B)")


if __name__ == "__main__":
    main()
