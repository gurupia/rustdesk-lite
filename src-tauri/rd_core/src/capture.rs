use xcap::Monitor;
use image::{DynamicImage, RgbaImage, ImageFormat};
use anyhow::Result;
use std::io::Cursor;
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MonitorInfo {
    pub id: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
}

pub struct CaptureEngine;

impl CaptureEngine {
    pub fn get_monitor_list() -> Result<Vec<MonitorInfo>> {
        let monitors = Monitor::all()?;
        let mut infos = Vec::new();
        for (index, monitor) in monitors.iter().enumerate() {
            infos.push(MonitorInfo {
                id: index as u32,
                name: monitor.name().to_string(),
                width: monitor.width(),
                height: monitor.height(),
            });
        }
        Ok(infos)
    }

    pub fn capture_screen(monitor_index: usize) -> Result<RgbaImage> {
        let monitors = Monitor::all()?;
        if let Some(monitor) = monitors.get(monitor_index) {
            let image = monitor.capture_image()?;
            Ok(image)
        } else {
            anyhow::bail!("Monitor not found")
        }
    }

    pub fn capture_screen_bytes(monitor_index: usize) -> Result<Vec<u8>> {
        let img = Self::capture_screen(monitor_index)?;
        let mut bytes: Vec<u8> = Vec::new();
        let mut cursor = Cursor::new(&mut bytes);
        DynamicImage::ImageRgba8(img).write_to(&mut cursor, ImageFormat::Png)?;
        Ok(bytes)
    }
}
