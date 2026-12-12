"""Compares `Detector` with a background model on decoded pixels. Needs NumPy, Pillow and Cargo.

Run from anywhere: python3 experiment.py
"""

import io
import subprocess
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

WIDTH, HEIGHT, FRAMES = 320, 240, 1000
ROWS, COLUMNS = HEIGHT // 8, WIDTH // 8

# Grey levels between a pixel and its model that make it foreground.
PIXEL_THRESHOLD = 20
# Foreground pixels that make a block foreground, out of 64.
BLOCK_THRESHOLD = 16

random = np.random.default_rng(1)


def texture(width, height, radius, contrast):
    """Blurred noise with a mean of zero and the given standard deviation."""
    noise = (random.random((height, width)) * 255).astype(np.uint8)
    blurred = np.array(Image.fromarray(noise).filter(ImageFilter.GaussianBlur(radius)), float)
    return (blurred - blurred.mean()) / blurred.std() * contrast


def visitor_left(frame):
    """Left edge of the visitor: enters at 200, stands still from 260 to 600, then leaves."""
    if 200 <= frame < 260:
        return int(WIDTH - (frame - 200) * 2.8)
    if 260 <= frame < 600:
        return 152
    if 600 <= frame < 660:
        return int(152 - (frame - 600) * 3.4)
    return None


def record():
    """Draws the scene and returns one JPEG image per frame."""
    room = 120 + texture(WIDTH, HEIGHT, 3, 15)
    leaves = 110 + texture(140, 120, 2, 25)
    visitor = 60 + texture(48, 64, 3, 10)
    images = []

    for frame in range(FRAMES):
        pixels = room.copy()
        x = round(6 + 4 * np.sin(frame / 4) + random.normal() * 0.7)
        y = round(5 + 2 * np.sin(frame / 7))
        pixels[8:104, 8:104] = leaves[y : y + 96, x : x + 96]

        left = visitor_left(frame)
        if left is not None:
            start, end = max(left, 0), min(left + 48, WIDTH)
            if end > start:
                pixels[136:200, start:end] = visitor[:, start - left : end - left]

        if frame >= 800:
            pixels += 20

        noisy = np.clip(pixels + random.normal(0, 2, pixels.shape), 0, 255).astype(np.uint8)
        buffer = io.BytesIO()
        Image.fromarray(noisy).save(buffer, "JPEG", quality=75)
        images.append(buffer.getvalue())

    return images


def detector_blocks(images):
    """Blocks reported by `Detector` of this crate."""
    manifest = Path(__file__).parent / "detector" / "Cargo.toml"

    with tempfile.NamedTemporaryFile(suffix=".mjpeg") as file:
        file.write(b"".join(images))
        file.flush()
        command = ["cargo", "run", "--quiet", "--release", "--manifest-path", manifest, "--", file.name]
        output = subprocess.run(command, capture_output=True, text=True, check=True).stdout

    lines = output.split("\n")[:-1]
    assert len(lines) == len(images)
    blocks = np.zeros((len(images), ROWS * COLUMNS), bool)
    for flags, line in zip(blocks, lines):
        flags[[int(index) for index in line.split()]] = True
    return blocks.reshape(-1, ROWS, COLUMNS)


def median_blocks(images, interval):
    """Blocks far from an approximated median that moves by one grey level every `interval` frames."""
    model = None
    blocks = []

    for frame, image in enumerate(images):
        pixels = np.array(Image.open(io.BytesIO(image))).astype(int)
        if model is None:
            model = pixels.copy()

        foreground = abs(pixels - model) > PIXEL_THRESHOLD
        counts = foreground.reshape(ROWS, 8, COLUMNS, 8).sum((1, 3))
        blocks.append(counts >= BLOCK_THRESHOLD)

        if frame % interval == 0:
            model += np.sign(pixels - model)

    return np.array(blocks)


def region(left, top, right, bottom):
    """Mask of a rectangle of blocks."""
    mask = np.zeros((ROWS, COLUMNS), bool)
    mask[top:bottom, left:right] = True
    return mask


def main():
    """Prints the share of flagged blocks per situation."""
    images = record()
    methods = [detector_blocks(images), median_blocks(images, 1), median_blocks(images, 8)]

    leaves = region(1, 1, 13, 13)
    spot = region(19, 17, 25, 25)
    still = ~region(0, 0, 14, 14) & ~region(0, 16, COLUMNS, 26)
    situations = [
        ("static scene with noise", still, 100, 200),
        ("waving leaves", leaves, 100, 200),
        ("visitor just stopped", spot, 262, 270),
        ("standing for 30 to 40 frames", spot, 290, 300),
        ("standing for 90 to 100 frames", spot, 350, 360),
        ("standing for 320 to 340 frames", spot, 580, 600),
        ("empty spot, 10 to 20 frames after leaving it", spot, 625, 635),
        ("empty spot, 165 to 185 frames after leaving it", spot, 780, 800),
        ("light 20 levels brighter", still, 800, 810),
        ("same light, 100 frames later", still, 900, 910),
    ]

    print("| Situation | `Detector` | Median, 1 step per frame | Median, 1 step per 8 frames |")
    print("|---|---|---|---|")
    for name, mask, start, end in situations:
        shares = [f"{100 * blocks[start:end][:, mask].mean():.1f} %" for blocks in methods]
        print(f"| {name} |", " | ".join(shares), "|")


if __name__ == "__main__":
    main()
