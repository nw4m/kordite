use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use anyhow::Result;
use image::DynamicImage;
use log::warn;
use reqwest::Client;

const MAX_CACHE_ENTRIES: usize = 50;
const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;

#[derive(Clone)]
pub struct CachedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct ImageCache {
    cache: HashMap<String, CachedImage>,
    http: Client,
}

impl ImageCache {
    pub fn new(http: Client) -> Self {
        Self { cache: HashMap::new(), http }
    }

    pub async fn get(&mut self, url: &str) -> Option<CachedImage> {
        if let Some(c) = self.cache.get(url) { return Some(c.clone()); }
        match self.download(url).await {
            Ok(img) => {
                if self.cache.len() >= MAX_CACHE_ENTRIES {
                    if let Some(k) = self.cache.keys().next().cloned() { self.cache.remove(&k); }
                }
                self.cache.insert(url.to_string(), img.clone());
                Some(img)
            }
            Err(e) => { warn!("img load failed {}: {}", url, e); None }
        }
    }

    async fn download(&self, url: &str) -> Result<CachedImage> {
        let res = self.http.get(url).send().await?;
        if let Some(len) = res.content_length() {
            if len as usize > MAX_IMAGE_BYTES { anyhow::bail!("too big"); }
        }
        let bytes = res.bytes().await?;
        let img = image::load_from_memory(&bytes)?;
        let img = resize_if_needed(img, 256, 256);
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        Ok(CachedImage { width: w, height: h, rgba: rgba.into_raw() })
    }
}

fn resize_if_needed(img: DynamicImage, max_w: u32, max_h: u32) -> DynamicImage {
    if img.width() <= max_w && img.height() <= max_h { return img; }
    img.resize(max_w, max_h, image::imageops::FilterType::Triangle)
}

pub type SharedImageCache = Arc<Mutex<ImageCache>>;

pub fn create_cache(http: Client) -> SharedImageCache {
    Arc::new(Mutex::new(ImageCache::new(http)))
}
