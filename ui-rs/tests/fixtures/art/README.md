# Test fixtures: album art pictures

Six small pictures, used by `src/art/tests.rs` (the decoder and the cache), the fake host (the
playlist tests and the shots) and the testbed check. They are embedded with `include_bytes!`, so a
test reads no file at run time. Total size is about 16 KB.

| File | What it is |
|---|---|
| `cover-rgb.jpg` | 300 x 300, a four-quadrant colour pattern with a white diagonal |
| `cover-wide.jpg` | 400 x 200, wide: letterboxed in the square |
| `cover-grey.jpg` | 40 x 40, **one channel** (a greyscale JPEG), for the 1-channel path |
| `cover-alpha.png` | 40 x 40 RGBA, a circle with transparent corners |
| `cover-truncated.jpg` | `cover-rgb.jpg` cut in half: the header promises more than the bytes give |
| `cover.webp` | a WebP, an unsupported magic the decoder must refuse |

How they were made, once, on this machine (Pillow was already installed; nothing was added):

```python
from PIL import Image, ImageDraw
im = Image.new("RGB", (300, 300))          # four quadrants + a white diagonal
...                                        # filled per quadrant, then ImageDraw.line(...)
im.save("cover-rgb.jpg", "JPEG", quality=85)
wide = Image.new("RGB", (400, 200)); ...    # a frame on a dark field
grey = Image.new("L", (40, 40), 128)       # "L" writes a single-component JPEG
grey.save("cover-grey.jpg", "JPEG", quality=90)
alpha = Image.new("RGBA", (40, 40), (0, 0, 0, 0))   # an ellipse, transparent corners
alpha.save("cover-alpha.png", "PNG")
data = open("cover-rgb.jpg", "rb").read()
open("cover-truncated.jpg", "wb").write(data[: len(data) // 2])
im.resize((32, 32)).save("cover.webp", "WEBP", quality=70)
```
