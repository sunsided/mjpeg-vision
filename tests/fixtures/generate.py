"""Creates the synthetic Motion JPEG fixtures. Needs NumPy and Pillow.

Run from this folder: python3 generate.py
"""

import io

import numpy as np
from PIL import Image

WIDTH, HEIGHT = 160, 120
Y, X = np.mgrid[0:HEIGHT, 0:WIDTH].astype(float)


def texture(x, y):
    """Smooth pattern without repetition, between about -1 and 1."""
    return (np.sin(0.31 * x + 0.12 * y) + np.sin(0.09 * x - 0.36 * y) + np.cos(0.013 * x * y**0.5)) / 3


def scene(visitor=None, light=0.0):
    """A room, optionally with a visitor of 32x48 pixels at the given position."""
    pixels = 110 + 25 * texture(X, Y) + light
    if visitor:
        left, top = visitor
        x, y = X - left, Y - top
        # Soft borders allow for positions between two pixels.
        inside = np.clip(np.minimum(np.minimum(x + 1, 32 - x), np.minimum(y + 1, 48 - y)), 0, 1)
        pixels += inside * (150 + 60 * texture(2 * x, 2 * np.abs(y)) - pixels)
    return pixels


def write(name, frames, qualities, noise=0.0):
    """Encodes frames as 4:2:0 JPEG and concatenates them."""
    random = np.random.default_rng(1)
    with open(name, "wb") as file:
        for pixels, quality in zip(frames, qualities):
            noisy = np.clip(pixels + random.normal(0, noise, pixels.shape), 0, 255).round()
            image = Image.fromarray(noisy.astype(np.uint8)).convert("RGB")
            buffer = io.BytesIO()
            image.save(buffer, "JPEG", quality=quality, subsampling=2)
            file.write(buffer.getvalue())


# Three empty frames, a visitor for three frames, the empty room again. Sensor noise.
positions = [None, None, None, (64, 40), (72, 40), (80, 40), None]
write("visitor.mjpeg", [scene(p) for p in positions], [60] * 7, noise=2.0)

# A visitor who moves by a tenth of a pixel per frame.
write("slow.mjpeg", [scene((64 + i / 10, 40)) for i in range(25)], [60] * 25)

# An empty room with noise while the camera regulates its quality.
write("quality.mjpeg", [scene()] * 6, [60, 75, 40, 85, 60, 30], noise=2.0)

# A lamp that adds 20 grey levels.
write("lamp.mjpeg", [scene(), scene(), scene(light=20), scene(light=20)], [60] * 4, noise=2.0)

# One image of poor quality, then an empty room for a while, then a visitor with little contrast.
faint = 0.65 * scene() + 0.35 * scene((64, 40))
write("dip.mjpeg", [scene()] * 12 + [faint] * 2, [60, 10] + [60] * 12, noise=2.0)
