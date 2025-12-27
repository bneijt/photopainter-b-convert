# Photo Painter B Convert

A Rust implementation of an image converter that processes images for e-ink displays or similar devices with limited color palettes.

## Overview

This tool converts images to a specific size and applies color quantization with a limited palette suitable for e-ink displays. It's a Rust port of the original Python implementation found in [`convert.py`](https://files.waveshare.com/wiki/common/ConverTo6c_bmp-7.3.zip).

## Features

- Floyd-Steinberg  dithering
- Saves processed images as BMP files with index naming for [Random picture showing firmware](https://github.com/bneijt/photopainter-b-firmware)

## Installation

1. Make sure you have Rust installed (https://rustup.rs/)
2. Clone this repository
3. Build the project:
   ```bash
   cargo build --release
   ```

## Usage

```bash
./target/release/photopainter_b_convert [OPTIONS] [[IMAGE_FILE] ... ]
```

### Arguments

- `<IMAGE_FILE>`: Path to the input image file

### Options

- `--dir <DIR>`: Force image orientation
  - `landscape`: 800x480 pixels
  - `portrait`: 480x800 pixels
  - If not specified, orientation is determined by image aspect ratio

## Color Palette

The tool uses a 6-color palette optimized for e-ink displays:
- Black (0, 0, 0)
- White (255, 255, 255)
- Red (255, 0, 0)
- Yellow (255, 255, 0)
- Blue (0, 0, 255)
- Green (0, 255, 0)
