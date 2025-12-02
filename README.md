# Photo Painter B Convert

A Rust implementation of an image converter that processes images for e-ink displays or similar devices with limited color palettes.

## Overview

This tool converts images to a specific size and applies color quantization with a limited palette suitable for e-ink displays. It's a Rust port of the original Python implementation found in `tmp/convert.py`.

## Features

- **Multiple resize modes**: Scale (maintain aspect ratio with padding) or Cut (crop to fit)
- **Direction control**: Force landscape (800x480) or portrait (480x800) orientation
- **Color quantization**: Reduces colors to a 6-color palette (black, white, red, yellow, blue, green)
- **Dithering support**: Floyd-Steinberg or no dithering
- **BMP output**: Saves processed images as BMP files

## Installation

1. Make sure you have Rust installed (https://rustup.rs/)
2. Clone this repository
3. Build the project:
   ```bash
   cargo build --release
   ```

## Usage

```bash
./target/release/photopainter_b_convert [OPTIONS] <IMAGE_FILE>
```

### Arguments

- `<IMAGE_FILE>`: Path to the input image file

### Options

- `--dir <DIR>`: Force image orientation
  - `landscape`: 800x480 pixels
  - `portrait`: 480x800 pixels
  - If not specified, orientation is determined by image aspect ratio

- `--mode <MODE>`: Image conversion mode (default: `scale`)
  - `scale`: Resize while maintaining aspect ratio, pad with white background
  - `cut`: Crop image to fit target dimensions exactly

- `--dither <DITHER>`: Dithering algorithm (default: `floyd-steinberg`)
  - `floyd-steinberg`: Apply Floyd-Steinberg dithering for better color transition
  - `none`: No dithering, use simple nearest color matching

### Examples

Basic conversion with default settings:
```bash
./target/release/photopainter_b_convert photo.jpg
```

Force portrait mode with cutting and no dithering:
```bash
./target/release/photopainter_b_convert photo.jpg --dir portrait --mode cut --dither none
```

Scale mode with Floyd-Steinberg dithering (default):
```bash
./target/release/photopainter_b_convert photo.jpg --mode scale --dither floyd-steinberg
```

## Output

The tool generates BMP files with the naming pattern:
```
{original_filename}_{mode}_output.bmp
```

For example, `photo.jpg` with scale mode becomes `photo_scale_output.bmp`.

## Color Palette

The tool uses a 6-color palette optimized for e-ink displays:
- Black (0, 0, 0)
- White (255, 255, 255)
- Red (255, 0, 0)
- Yellow (255, 255, 0)
- Blue (0, 0, 255)
- Green (0, 255, 0)

## Technical Details

### Scaling Mode
- Calculates the maximum scale ratio to fit the image within target dimensions
- Maintains original aspect ratio
- Centers the scaled image on a white background

### Cutting Mode
- Determines whether to crop width or height based on aspect ratios
- Crops from the center of the image
- Resizes the cropped image to exact target dimensions

### Dithering
- **Floyd-Steinberg**: Distributes quantization error to neighboring pixels for smoother transitions
- **None**: Simple nearest-color matching without error diffusion

## Dependencies

- `image`: Image processing and format support
- `clap`: Command-line argument parsing

## Comparison with Python Version

This Rust implementation provides the same functionality as the original Python version with the following benefits:
- Significantly faster processing
- Single binary with no runtime dependencies
- Memory efficient
- Cross-platform compilation support

The output should be nearly identical to the Python version, with minor differences due to different image processing libraries and floating-point precision.

## Building from Source

```bash
# Clone the repository
git clone <repository-url>
cd photopainter_b_convert

# Build in release mode for best performance
cargo build --release

# The binary will be available at ./target/release/photopainter_b_convert
```

## License

[Add your license information here]