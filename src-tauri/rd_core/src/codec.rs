use anyhow::Result;
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::io::Cursor;

pub trait Encoder {
    fn encode(&mut self, image: RgbaImage) -> Result<Vec<u8>>;
}

pub struct MjpegEncoder {
    quality: u8,
}

impl MjpegEncoder {
    pub fn new(quality: u8) -> Self {
        Self { quality }
    }
}

impl Encoder for MjpegEncoder {
    fn encode(&mut self, image: RgbaImage) -> Result<Vec<u8>> {
        let mut bytes: Vec<u8> = Vec::new();
        let mut cursor = Cursor::new(&mut bytes);
        // Note: image crate's JPEG encoder quality is not easily adjustable via write_to
        // We might need to use JpegEncoder directly if we want quality control.
        // For now, write_to is simple.
        // DynamicImage::ImageRgba8(image).write_to(&mut cursor, ImageFormat::Jpeg)?;
        
        // To control quality:
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, self.quality);
        encoder.encode_image(&image)?;
        
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn test_mjpeg_encoding() {
        let mut encoder = MjpegEncoder::new(80);
        let img = RgbaImage::from_pixel(10, 10, Rgba([255, 0, 0, 255]));
        let result = encoder.encode(img);
        assert!(result.is_ok());
        let bytes = result.unwrap();
        assert!(!bytes.is_empty());
        // Check for JPEG header
        assert_eq!(bytes[0], 0xFF);
        assert_eq!(bytes[1], 0xD8);
    }
}
