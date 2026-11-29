// Async image loader - downloads images in the background and stores them as egui textures
use std::collections::HashMap;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use log::warn;

#[derive(Clone, PartialEq, Eq)]
pub enum ImgState {
    Loading,
    Failed,
}

pub struct ImageCache {
    textures: HashMap<String, TextureHandle>,
    pending: HashMap<String, ImgState>,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self {
            textures: HashMap::new(),
            pending: HashMap::new(),
        }
    }
}

impl ImageCache {
    /// Returns the texture if loaded, and kicks off a download if not seen before.
    /// Returns None while loading.
    pub fn get_or_fetch(
        &mut self,
        url: &str,
        ctx: &Context,
        rt: &tokio::runtime::Runtime,
    ) -> Option<&TextureHandle> {
        if self.textures.contains_key(url) {
            return self.textures.get(url);
        }
        if self.pending.contains_key(url) {
            return None;
        }

        self.pending.insert(url.to_string(), ImgState::Loading);

        let url_owned = url.to_string();
        let ctx2 = ctx.clone();

        // channel to send result back
        let (tx, rx) = std::sync::mpsc::sync_channel::<Option<ColorImage>>(1);

        rt.spawn(async move {
            let result = download_image(&url_owned).await;
            match result {
                Ok(img) => { tx.send(Some(img)).ok(); }
                Err(e) => { warn!("img fetch {url_owned}: {e}"); tx.send(None).ok(); }
            }
            ctx2.request_repaint();
        });

        // store a pending entry with a one-shot receiver
        // We'll poll it next frame via poll_pending
        // For simplicity: re-check on next repaint via a background thread trick
        // Actually: spawn a thread to block-wait and insert texture
        let url2 = url.to_string();
        let ctx3 = ctx.clone();
        // We use a thread_local channel workaround: store pending rx in a static queue
        PENDING_QUEUE.with(|q| {
            q.borrow_mut().push((url2, rx, ctx3));
        });

        None
    }

    /// Call once per frame to move finished downloads into textures
    pub fn poll(&mut self) {
        PENDING_QUEUE.with(|q| {
            let mut queue = q.borrow_mut();
            queue.retain(|(url, rx, _ctx)| {
                match rx.try_recv() {
                    Ok(Some(img)) => {
                        // insert into textures - but we need ctx here
                        // store img in a separate ready list
                        READY_QUEUE.with(|rq| {
                            rq.borrow_mut().push((url.clone(), img));
                        });
                        self.pending.remove(url);
                        false // remove from pending queue
                    }
                    Ok(None) => {
                        // failed
                        self.pending.insert(url.clone(), ImgState::Failed);
                        false
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => true, // keep waiting
                    Err(_) => false, // disconnected
                }
            });
        });
    }

    /// Uploads ready ColorImages to GPU textures - must be called with ctx
    pub fn upload_ready(&mut self, ctx: &Context) {
        READY_QUEUE.with(|rq| {
            let mut ready = rq.borrow_mut();
            for (url, img) in ready.drain(..) {
                let handle = ctx.load_texture(
                    &url,
                    img,
                    TextureOptions::LINEAR,
                );
                self.textures.insert(url, handle);
            }
        });
    }
}

thread_local! {
    static PENDING_QUEUE: std::cell::RefCell<Vec<(
        String,
        std::sync::mpsc::Receiver<Option<ColorImage>>,
        Context,
    )>> = std::cell::RefCell::new(Vec::new());

    static READY_QUEUE: std::cell::RefCell<Vec<(String, ColorImage)>>
        = std::cell::RefCell::new(Vec::new());
}

async fn download_image(url: &str) -> anyhow::Result<ColorImage> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0")
        .timeout(std::time::Duration::from_secs(10))
        .build()?;

    let bytes = client.get(url).send().await?.bytes().await?;
    if bytes.len() > 8 * 1024 * 1024 {
        anyhow::bail!("image too large");
    }

    let img = image::load_from_memory(&bytes)?;
    // resize to max 128x128 for icons
    let img = img.resize(128, 128, image::imageops::FilterType::Triangle);
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        rgba.as_raw(),
    ))
}

// keep old create_cache signature so other code doesn't break
pub type SharedImageCache = ();
pub fn create_cache(_http: reqwest::Client) -> SharedImageCache {}
