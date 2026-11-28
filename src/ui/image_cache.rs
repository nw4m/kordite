// downloads and caches images (avatars, attachments)
// keeps things in memory with a simple size limit so we don't eat all the RAM
// on a 2gb machine we can't afford to be greedy

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use anyhow::Result;
use image::DynamicImage;
use log::{debug, warn};
use reqwest::Client;

const MAX_CACHE_ENTRIES: usize = 50; // enough for one server session
const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024; // 5mb, skip anything bigger

#[derive(Clone)]
pub struct CachedImage {
    pub width: u32,
    pub height: u32,
    // raw RGBA bytes ready to pass to slint
    pub rgba: Vec<u8>,
}

pub struct ImageCache {
    cache: HashMap<String, CachedImage>,
    http: Client,
}

impl ImageCache {
    pub fn new(http: Client) -> Self {
        Self {
            cache: HashMap::new(),
            http,
        }
    }

    // get image, downloads if not cached
    pub async fn get(&mut self, url: &str) -> Option<CachedImage> {
        if let Some(cached) = self.cache.get(url) {
            return Some(cached.clone());
        }

        match self.download(url).await {
            Ok(img) => {
                // evict oldest if we're at the limit
                if self.cache.len() >= MAX_CACHE_ENTRIES {
                    // just remove the first key, good enough
                    if let Some(key) = self.cache.keys().next().cloned() {
                        self.cache.remove(&key);
                    }
                }

                self.cache.insert(url.to_string(), img.clone());
                Some(img)
            }
            Err(e) => {
                warn!("failed to load image {}: {}", url, e);
                None
            }
        }
    }

    async fn download(&self, url: &str) -> Result<CachedImage> {
        debug!("downloading image: {}", url);

        let res = self.http.get(url).send().await?;

        // check content-length before downloading the whole thing
        if let Some(len) = res.content_length() {
            if len as usize > MAX_IMAGE_BYTES {
                anyhow::bail!("image too large: {}mb", len / 1024 / 1024);
            }
        }

        let bytes = res.bytes().await?;

        if bytes.len() > MAX_IMAGE_BYTES {
            anyhow::bail!("image too large after download");
        }

        // decode the image
        let img = image::load_from_memory(&bytes)?;

        // resize if too big - old hardware doesn't need 4k avatars
        let img = resize_if_needed(img, 256, 256);

        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();

        Ok(CachedImage {
            width,
            height,
            rgba: rgba.into_raw(),
        })
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }
}

// only resize if the image is bigger than max_w x max_h
// keeps aspect ratio
fn resize_if_needed(img: DynamicImage, max_w: u32, max_h: u32) -> DynamicImage {
    let (w, h) = (img.width(), img.height());
    if w <= max_w && h <= max_h {
        return img;
    }
    img.resize(max_w, max_h, image::imageops::FilterType::Triangle)
}

// shared handle so multiple parts of the app can use the cache
pub type SharedImageCache = Arc<Mutex<ImageCache>>;

pub fn create_cache(http: Client) -> SharedImageCache {
    Arc::new(Mutex::new(ImageCache::new(http)))
}
