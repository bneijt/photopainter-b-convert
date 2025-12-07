use clap::{Parser, ValueEnum};
use image::{DynamicImage, GenericImageView, ImageBuffer, Rgb, RgbImage};
use nom_exif::*;
use std::path::Path;
use tracing::{debug, error, info};
use tracing_subscriber;

#[derive(Debug, Clone, ValueEnum)]
enum Direction {
    Landscape,
    Portrait,
}

#[derive(Debug, Clone, ValueEnum)]
enum Mode {
    Scale,
    Cut,
}

#[derive(Debug, Clone, ValueEnum)]
enum Dither {
    None,
    FloydSteinberg,
}

#[derive(Parser)]
#[command(name = "convert")]
#[command(about = "Process some images")]
struct Args {
    /// Input image file
    image_file: String,

    /// Image direction (landscape or portrait)
    #[arg(long, value_enum)]
    dir: Option<Direction>,

    /// Image dithering algorithm
    #[arg(long, value_enum, default_value = "floyd-steinberg")]
    dither: Dither,
}

fn main() {
    // Initialize tracing
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    let args = Args::parse();

    // Check if input file exists
    if !Path::new(&args.image_file).exists() {
        error!("Error: file {} does not exist", args.image_file);
        std::process::exit(1);
    }

    // Read input image
    let mut input_image = match image::open(&args.image_file) {
        Ok(img) => img,
        Err(e) => {
            error!("Error opening image {}: {}", args.image_file, e);
            std::process::exit(1);
        }
    };

    input_image = apply_exif_orientation(input_image, &args.image_file)
        .expect("Should be able to parse image information");

    let (width, height) = input_image.dimensions();

    // Determine target size
    let (target_width, target_height) = match args.dir {
        Some(Direction::Landscape) => (800u32, 480u32),
        Some(Direction::Portrait) => (480u32, 800u32),
        None => {
            if width > height {
                (800u32, 480u32)
            } else {
                (480u32, 800u32)
            }
        }
    };

    let processed_image = scale_image(&input_image, target_width, target_height);
    let quantized_image = quantize_image(&processed_image, &args.dither);

    // Generate output filename
    let input_path = Path::new(&args.image_file);
    let stem = input_path.file_stem().unwrap().to_str().unwrap();
    let output_filename = format!("pic/{}.bmp", stem);
    // mkdir if not exists
    let output_dir = Path::new("pic");
    if !output_dir.exists() {
        std::fs::create_dir_all(output_dir).expect("Failed to create output directory");
    }

    // Save output image
    if let Err(e) = quantized_image.save(&output_filename) {
        error!("Error saving image: {}", e);
        std::process::exit(1);
    }

    info!(
        "Successfully converted {} to {}",
        args.image_file, output_filename
    );
}

fn scale_image(input_image: &DynamicImage, target_width: u32, target_height: u32) -> DynamicImage {
    let (width, height) = input_image.dimensions();

    // Calculate scale ratio to fit within target dimensions while maintaining aspect ratio
    let scale_ratio =
        (target_width as f32 / width as f32).min(target_height as f32 / height as f32);

    let resized_width = (width as f32 * scale_ratio) as u32;
    let resized_height = (height as f32 * scale_ratio) as u32;

    // Resize image
    let resized_image = input_image.resize(
        resized_width,
        resized_height,
        image::imageops::FilterType::Lanczos3,
    );

    // Create target canvas with white background
    let mut canvas = RgbImage::new(target_width, target_height);
    for pixel in canvas.pixels_mut() {
        *pixel = Rgb([255, 255, 255]);
    }

    // Calculate centering position
    debug!(
        resized_with = resized_image.width(),
        resized_height = resized_image.height(),
        "Resized image dimensions"
    );
    let left = (target_width - resized_image.width()) / 2;
    let top = (target_height - resized_image.height()) / 2;

    // Paste resized image onto canvas
    let resized_rgb = resized_image.to_rgb8();
    for (x, y, pixel) in resized_rgb.enumerate_pixels() {
        let target_x = left + x;
        let target_y = top + y;
        if target_x < target_width && target_y < target_height {
            canvas.put_pixel(target_x, target_y, *pixel);
        }
    }

    DynamicImage::ImageRgb8(canvas)
}

fn quantize_image(input_image: &DynamicImage, dither: &Dither) -> DynamicImage {
    let rgb_image = input_image.to_rgb8();
    let (width, height) = rgb_image.dimensions();

    let palette = vec![
        [0, 0, 0],       // black
        [255, 255, 255], // white
        [255, 255, 0],   // yellow
        [255, 0, 0],     // red
        [0, 0, 255],     // blue
        [0, 255, 0],     // green
    ];

    let mut output = ImageBuffer::new(width, height);

    match dither {
        Dither::None => {
            // Simple nearest color matching
            for (x, y, pixel) in rgb_image.enumerate_pixels() {
                let quantized_color = find_nearest_color(&pixel.0, &palette);
                output.put_pixel(x, y, Rgb(quantized_color));
            }
        }
        Dither::FloydSteinberg => {
            // Floyd-Steinberg dithering
            let mut error_buffer: Vec<Vec<[f32; 3]>> =
                vec![vec![[0.0; 3]; width as usize]; height as usize];

            for y in 0..height {
                for x in 0..width {
                    let original_pixel = rgb_image.get_pixel(x, y).0;

                    // Add accumulated error
                    let adjusted_pixel = [
                        (original_pixel[0] as f32 + error_buffer[y as usize][x as usize][0])
                            .clamp(0.0, 255.0),
                        (original_pixel[1] as f32 + error_buffer[y as usize][x as usize][1])
                            .clamp(0.0, 255.0),
                        (original_pixel[2] as f32 + error_buffer[y as usize][x as usize][2])
                            .clamp(0.0, 255.0),
                    ];

                    let quantized_color = find_nearest_color(
                        &[
                            adjusted_pixel[0] as u8,
                            adjusted_pixel[1] as u8,
                            adjusted_pixel[2] as u8,
                        ],
                        &palette,
                    );

                    output.put_pixel(x, y, Rgb(quantized_color));

                    // Calculate quantization error
                    let error = [
                        adjusted_pixel[0] - quantized_color[0] as f32,
                        adjusted_pixel[1] - quantized_color[1] as f32,
                        adjusted_pixel[2] - quantized_color[2] as f32,
                    ];

                    // Distribute error to neighboring pixels
                    if x + 1 < width {
                        for i in 0..3 {
                            error_buffer[y as usize][(x + 1) as usize][i] += error[i] * 7.0 / 16.0;
                        }
                    }
                    if y + 1 < height {
                        if x > 0 {
                            for i in 0..3 {
                                error_buffer[(y + 1) as usize][(x - 1) as usize][i] +=
                                    error[i] * 3.0 / 16.0;
                            }
                        }
                        for i in 0..3 {
                            error_buffer[(y + 1) as usize][x as usize][i] += error[i] * 5.0 / 16.0;
                        }
                        if x + 1 < width {
                            for i in 0..3 {
                                error_buffer[(y + 1) as usize][(x + 1) as usize][i] +=
                                    error[i] * 1.0 / 16.0;
                            }
                        }
                    }
                }
            }
        }
    }

    DynamicImage::ImageRgb8(output)
}

fn find_nearest_color(pixel: &[u8; 3], palette: &[[u8; 3]]) -> [u8; 3] {
    let mut min_distance = f32::INFINITY;
    let mut nearest_color = palette[0];

    for &color in palette {
        let distance = ((pixel[0] as f32 - color[0] as f32).powi(2)
            + (pixel[1] as f32 - color[1] as f32).powi(2)
            + (pixel[2] as f32 - color[2] as f32).powi(2))
        .sqrt();

        if distance < min_distance {
            min_distance = distance;
            nearest_color = color;
        }
    }

    nearest_color
}

fn apply_exif_orientation(image: DynamicImage, file_path: &str) -> Result<DynamicImage> {
    let mut parser = MediaParser::new();

    let ms = MediaSource::file_path(file_path)?;
    if (!ms.has_exif()) {
        debug!("No EXIF data found");
        return Ok(image);
    }
    let iter_result: Result<ExifIter> = parser.parse(ms);

    match iter_result {
        Ok(iter) => {
            let exif: Exif = iter.into();
            match exif.get(ExifTag::Orientation) {
                Some(orientation) => {
                    let orientation = orientation.as_u16();
                    // Apply transformation based on orientation value
                    Ok(match orientation {
                        Some(1) => image,                     // Normal
                        Some(2) => image.fliph(),             // Flip horizontal
                        Some(3) => image.rotate180(),         // Rotate 180°
                        Some(4) => image.flipv(),             // Flip vertical
                        Some(5) => image.rotate90().fliph(),  // Rotate 90° CW + flip horizontal
                        Some(6) => image.rotate90(),          // Rotate 90° CW
                        Some(7) => image.rotate270().fliph(), // Rotate 90° CCW + flip horizontal
                        Some(8) => image.rotate270(),         // Rotate 90° CCW
                        _ => image,                           // Unknown orientation, return as-is
                    })
                }
                None => Ok(image), // No orientation tag found
            }
        }
        Err(e) => {
            error!("Failed to parse EXIF data in {}: {}", file_path, e);
            Ok(image)
        }
    }
}
