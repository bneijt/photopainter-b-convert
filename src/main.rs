use clap::{Parser, ValueEnum};
use histogram_equalization::{ClaheGridSize, clahe_lab_rgb};
use image::{DynamicImage, GenericImageView, ImageBuffer, Rgb, RgbImage};
use nom_exif::{Exif, ExifIter, ExifTag, MediaParser, MediaSource};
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
    /// Input image files
    image_files: Vec<String>,

    /// Image direction (landscape or portrait)
    #[arg(long, value_enum)]
    dir: Option<Direction>,

    /// Image dithering algorithm
    #[arg(long, value_enum, default_value = "floyd-steinberg")]
    dither: Dither,

    /// Apply CLAHE (Contrast Limited Adaptive Histogram Equalization) for enhanced contrast
    #[arg(long, help = "Apply CLAHE for better contrast and detail enhancement")]
    clahe: bool,
}

fn main() {
    // Initialize tracing with per-module log level filtering
    use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

    let filter = EnvFilter::new("info").add_directive("nom_exif=warn".parse().unwrap());

    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(filter)
        .init();

    let args = Args::parse();

    // Check if any input files were provided
    if args.image_files.is_empty() {
        error!("Error: no input files provided");
        std::process::exit(1);
    }

    // Create output directory if it doesn't exist
    let output_dir = Path::new("pic");
    if !output_dir.exists() {
        std::fs::create_dir_all(output_dir).expect("Failed to create output directory");
    }

    // Process each input file
    for (index, image_file) in args.image_files.iter().enumerate() {
        let output_filename = format!("pic/{:04}.bmp", index + 1);
        
        info!("Processing file {} of {}: {}", index + 1, args.image_files.len(), image_file);
        
        if let Err(e) = process_image(image_file, &output_filename, &args) {
            error!("Error processing {}: {}", image_file, e);
            std::process::exit(1);
        }
        
        info!("Successfully converted {} to {}", image_file, output_filename);
    }
    
    info!("All {} files processed successfully", args.image_files.len());
}

fn process_image(image_file: &str, output_filename: &str, args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    // Check if input file exists
    if !Path::new(image_file).exists() {
        return Err(format!("file {} does not exist", image_file).into());
    }

    // Read input image
    let mut input_image = image::open(image_file)
        .map_err(|e| format!("Error opening image {}: {}", image_file, e))?;

    input_image = match apply_exif_orientation(input_image.clone(), image_file) {
        Ok(img) => img,
        Err(e) => {
            error!(
                "Failed to apply EXIF orientation for '{}': {}",
                image_file, e
            );
            input_image
        }
    };

    let (width, height) = input_image.dimensions();

    // If we skip portrait images, return early
    if let Some(Direction::Landscape) = args.dir {
        if height > width {
            info!("Skipping portrait image '{}' as per --dir landscape option", image_file);
            return Ok(());
        }
    }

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

    let mut scaled_image = scale_image(&input_image, target_width, target_height);
    // Assert that the scaled image dimensions match the target dimensions
    assert_eq!(scaled_image.dimensions(), (target_width, target_height));

    // Apply CLAHE equalization if requested
    if args.clahe {
        info!("Applying CLAHE (Contrast Limited Adaptive Histogram Equalization)");
        scaled_image = apply_clahe(&scaled_image);
    } else {
        normalize_image(&mut scaled_image);
    }

    // Scale the image
    let quantized_image = quantize_image(&scaled_image, &args.dither);

    // Save output image
    quantized_image.save(output_filename)
        .map_err(|e| format!("Error saving image: {}", e))?;

    Ok(())
}

fn scale_image(input_image: &DynamicImage, target_width: u32, target_height: u32) -> DynamicImage {
    let (width, height) = input_image.dimensions();

    // Calculate scale ratio to fit within target dimensions while maintaining aspect ratio
    let width_fit_ratio = target_width as f32 / width as f32;
    let height_fit_ratio = target_height as f32 / height as f32;
    let scale_ratio =
        (target_width as f32 / width as f32).min(target_height as f32 / height as f32);

    // Calculate potential white borders
    let lr_border = target_width as f32 - (width as f32 * scale_ratio);
    let tb_border = target_height as f32 - (height as f32 * scale_ratio);
    info!("LR border: {}, TB border: {}", lr_border, tb_border);

    // Check if we should overfit to remove small borders (90px or less)
    let should_overfit =
        (lr_border > 1.0 && lr_border <= 160.0) || (tb_border > 1.0 && tb_border <= 160.0);

    if should_overfit {
        debug!("Small border detected, overfitting image to remove borders");

        // Calculate scale ratio to fill target dimensions (overfit)
        let overfit_scale_ratio = width_fit_ratio.max(height_fit_ratio);

        let overfit_width = (width as f32 * overfit_scale_ratio).ceil() as u32;
        let overfit_height = (height as f32 * overfit_scale_ratio).ceil() as u32;

        // Resize image to overfit
        let overfit_image = input_image.resize(
            overfit_width,
            overfit_height,
            image::imageops::FilterType::Lanczos3,
        );

        // Calculate crop position to center the image
        let crop_x = if overfit_width > target_width {
            (overfit_width - target_width) / 2
        } else {
            0
        };
        let crop_y = if overfit_height > target_height {
            (overfit_height - target_height) / 2
        } else {
            0
        };

        // Crop to target dimensions - ensure we get exactly target dimensions
        let cropped = overfit_image.crop_imm(crop_x, crop_y, target_width, target_height);

        info!(
            overfit_width = overfit_width,
            overfit_height = overfit_height,
            crop_x = crop_x,
            crop_y = crop_y,
            "Overfitted and cropped image"
        );

        ensure_exact_dimensions(cropped, target_width, target_height)
    } else {
        let resized_width = (width as f32 * scale_ratio) as u32;
        let resized_height = (height as f32 * scale_ratio) as u32;

        // Original behavior: resize and center on white canva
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

        // Calculate centering position for the resized image
        let horizontal_border = (target_width - resized_image.width()) / 2;
        let vertical_border = (target_height - resized_image.height()) / 2;

        debug!(
            resized_width = resized_image.width(),
            resized_height = resized_image.height(),
            horizontal_border = horizontal_border,
            vertical_border = vertical_border,
            "Using original scaling with white borders"
        );
        let left = horizontal_border;
        let top = vertical_border;

        // Paste resized image onto canvas
        let resized_rgb = resized_image.to_rgb8();
        for (x, y, pixel) in resized_rgb.enumerate_pixels() {
            let target_x = left + x;
            let target_y = top + y;
            if target_x < target_width && target_y < target_height {
                canvas.put_pixel(target_x, target_y, *pixel);
            }
        }

        ensure_exact_dimensions(DynamicImage::ImageRgb8(canvas), target_width, target_height)
    }
}

fn ensure_exact_dimensions(
    mut image: DynamicImage,
    target_width: u32,
    target_height: u32,
) -> DynamicImage {
    let (current_width, current_height) = image.dimensions();

    if current_width == target_width && current_height == target_height {
        return image;
    }

    debug!(
        "Adjusting dimensions from {}x{} to {}x{}",
        current_width, current_height, target_width, target_height
    );

    // Create target canvas with white background
    let mut canvas = RgbImage::new(target_width, target_height);
    for pixel in canvas.pixels_mut() {
        *pixel = Rgb([255, 255, 255]);
    }

    // Calculate centering position
    let paste_x = if current_width < target_width {
        (target_width - current_width) / 2
    } else {
        0
    };
    let paste_y = if current_height < target_height {
        (target_height - current_height) / 2
    } else {
        0
    };

    // If source is larger, crop it first
    if current_width > target_width || current_height > target_height {
        let crop_x = if current_width > target_width {
            (current_width - target_width) / 2
        } else {
            0
        };
        let crop_y = if current_height > target_height {
            (current_height - target_height) / 2
        } else {
            0
        };

        let crop_width = target_width.min(current_width);
        let crop_height = target_height.min(current_height);

        image = image.crop_imm(crop_x, crop_y, crop_width, crop_height);
    }

    // Paste the image onto the canvas
    let source_rgb = image.to_rgb8();
    for (x, y, pixel) in source_rgb.enumerate_pixels() {
        let target_x = paste_x + x;
        let target_y = paste_y + y;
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

fn apply_clahe(input_image: &DynamicImage) -> DynamicImage {
    debug!("Starting CLAHE processing in LAB color space");

    let rgb_image = input_image.to_rgb8();
    let (width, height) = rgb_image.dimensions();

    // Convert RGB to flat vector for CLAHE processing
    let mut rgb_data = Vec::with_capacity((width * height * 3) as usize);
    for pixel in rgb_image.pixels() {
        rgb_data.push(pixel[0]);
        rgb_data.push(pixel[1]);
        rgb_data.push(pixel[2]);
    }

    // Apply CLAHE in LAB color space (8x8 tiles, clip limit 2.0)
    let mut enhanced_data = vec![0u8; rgb_data.len()];
    let grid_size = ClaheGridSize::new(8, 8);

    clahe_lab_rgb(
        &rgb_data,
        (width * 3) as u32, // src_stride
        &mut enhanced_data,
        (width * 3) as u32, // dst_stride
        width,
        height,
        2.0, // threshold
        grid_size,
        256, // bins_count
    );

    debug!("CLAHE processing completed, converting back to RGB");

    // Convert back to ImageBuffer
    let mut output = ImageBuffer::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 3) as usize;
            output.put_pixel(
                x,
                y,
                Rgb([
                    enhanced_data[idx],
                    enhanced_data[idx + 1],
                    enhanced_data[idx + 2],
                ]),
            );
        }
    }

    DynamicImage::ImageRgb8(output)
}

fn normalize_image(input_image: &mut DynamicImage) {
    debug!("Starting brightness normalization");
    
    let rgb_image = input_image.to_rgb8();
    let (width, height) = rgb_image.dimensions();
    
    // Calculate current brightness statistics
    let mut min_brightness = 255u8;
    let mut max_brightness = 0u8;
    
    for pixel in rgb_image.pixels() {
        // Calculate perceived brightness (luminance)
        let brightness = ((0.299 * pixel[0] as f32) + 
                         (0.587 * pixel[1] as f32) + 
                         (0.114 * pixel[2] as f32)) as u8;
        
        min_brightness = min_brightness.min(brightness);
        max_brightness = max_brightness.max(brightness);
    }
    
    debug!("Original brightness range: {} - {}", min_brightness, max_brightness);
    
    // If the image already has good contrast, skip normalization
    if max_brightness - min_brightness < 50 {
        debug!("Low contrast detected, applying normalization");
    } else if min_brightness > 30 && max_brightness < 225 {
        debug!("Good brightness range, skipping normalization");
        return;
    }
    
    // Calculate normalization parameters
    let range = max_brightness as f32 - min_brightness as f32;
    if range < 1.0 {
        debug!("No brightness variation, skipping normalization");
        return;
    }
    
    // Create normalized image
    let mut output = ImageBuffer::new(width, height);
    for (x, y, pixel) in rgb_image.enumerate_pixels() {
        let normalized_pixel = Rgb([
            normalize_channel(pixel[0], min_brightness, range),
            normalize_channel(pixel[1], min_brightness, range),
            normalize_channel(pixel[2], min_brightness, range),
        ]);
        output.put_pixel(x, y, normalized_pixel);
    }
    
    *input_image = DynamicImage::ImageRgb8(output);
    debug!("Brightness normalization completed");
}

fn normalize_channel(value: u8, min_value: u8, range: f32) -> u8 {
    let normalized = ((value as f32 - min_value as f32) / range * 255.0)
        .clamp(0.0, 255.0);
    normalized as u8
}

fn apply_exif_orientation(
    image: DynamicImage,
    file_path: &str,
) -> Result<DynamicImage, Box<dyn std::error::Error>> {
    let mut parser = MediaParser::new();

    let ms = MediaSource::file_path(file_path)?;
    if !ms.has_exif() {
        debug!("No EXIF data found");
        return Ok(image);
    }
    let iter_result: Result<ExifIter, _> = parser.parse(ms);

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
