//! Non-blocking CDN image fetcher with local disk cache and egui TextureHandle storage.
//! URL rules match `src/lib/images.ts`.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::time::Duration;
use zoot_core::cloud::discover_supabase_config;

const DEFAULT_CDN_BASE: &str =
    "https://kjaqndxaluanpaaijtge.supabase.co/storage/v1/object/public/game-assets/images";

fn cdn_base() -> &'static str {
    static BASE: OnceLock<String> = OnceLock::new();
    BASE.get_or_init(|| {
        if let Ok(v) = std::env::var("ZOOT_CDN_BASE")
            && !v.trim().is_empty()
        {
            return v.trim().trim_end_matches('/').to_string();
        }
        if let Some(bundled) = option_env!("ZOOT_BUNDLED_CDN_BASE")
            && !bundled.trim().is_empty()
        {
            return bundled.trim().trim_end_matches('/').to_string();
        }
        if let Some(cfg) = discover_supabase_config() {
            return format!(
                "{}/storage/v1/object/public/game-assets/images",
                cfg.url.trim_end_matches('/')
            );
        }
        DEFAULT_CDN_BASE.to_string()
    })
}

fn encode_asset_id(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '#' | '[' | ']' | ' ' | '\'' => out.push('_'),
            '+' => out.push('p'),
            _ => out.push(ch),
        }
    }
    out
}

pub fn avatar_url(op_id: &str, elite: i32, skin_avatar_id: Option<&str>) -> String {
    let base = cdn_base();
    if let Some(skin) = skin_avatar_id
        && !skin.is_empty()
    {
        return format!("{base}/avatars/{}.webp", encode_asset_id(skin));
    }
    let mut id = op_id.to_string();
    if elite >= 2 {
        id.push_str("_2");
    } else if elite == 1 && op_id == "char_002_amiya" {
        id.push_str("_1");
    }
    format!("{base}/avatars/{}.webp", encode_asset_id(&id))
}

pub fn item_url(icon_id: &str) -> String {
    format!("{}/items/{}.webp", cdn_base(), encode_asset_id(icon_id))
}

pub fn class_url(class_name: &str) -> String {
    format!(
        "{}/classes/class_{}.webp",
        cdn_base(),
        encode_asset_id(&class_name.to_lowercase())
    )
}

pub fn skill_url(icon_id: &str) -> String {
    format!(
        "{}/skills/{}.webp",
        cdn_base(),
        encode_asset_id(&icon_id.replace('#', "_"))
    )
}

pub fn module_art_url(module_id: &str) -> String {
    format!("{}/equip/{}.webp", cdn_base(), encode_asset_id(module_id))
}

pub fn module_stage_url(stage: i32) -> String {
    let clamped = stage.clamp(1, 3);
    format!("{}/equip/img_stg{clamped}.webp", cdn_base())
}

pub fn rank_url(skill_level: i32, mastery: i32) -> String {
    if mastery > 0 {
        format!("{}/rank/m-{}.webp", cdn_base(), mastery.clamp(1, 3))
    } else {
        format!("{}/rank/{}.webp", cdn_base(), skill_level.clamp(1, 7))
    }
}

pub fn potential_url(potential: i32) -> String {
    format!("{}/potential/{}.webp", cdn_base(), potential.clamp(1, 6))
}

struct LoadedImage {
    url: String,
    image: Option<ColorImage>,
}

struct JobQueue {
    queue: VecDeque<String>,
}

pub struct ImageCache {
    textures: HashMap<String, Option<TextureHandle>>,
    in_flight: HashSet<String>,
    tx_done: mpsc::Sender<LoadedImage>,
    rx_done: mpsc::Receiver<LoadedImage>,
    jobs: Arc<(Mutex<JobQueue>, Condvar)>,
}

fn cache_file_for_url(cache_dir: &Option<PathBuf>, url: &str) -> Option<PathBuf> {
    let dir = cache_dir.as_ref()?;
    let rel = url
        .strip_prefix(cdn_base())
        .unwrap_or(url)
        .trim_start_matches('/');
    let safe_name: String = rel
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '%' => '_',
            _ => c,
        })
        .collect();
    Some(dir.join(safe_name))
}

fn fetch_and_decode(
    agent: &ureq::Agent,
    cache_dir: &Option<PathBuf>,
    url: &str,
) -> Option<ColorImage> {
    let disk_path = cache_file_for_url(cache_dir, url);

    let bytes = if let Some(path) = disk_path.as_ref().filter(|p| p.is_file()) {
        fs::read(path).ok()
    } else {
        None
    };

    let raw = match bytes {
        Some(b) => b,
        None => {
            let mut resp = agent.get(url).call().ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let data = resp.body_mut().read_to_vec().ok()?;
            if let Some(path) = disk_path {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(path, &data);
            }
            data
        }
    };

    let dyn_img = image::load_from_memory(&raw).ok()?;
    let rgba = dyn_img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

impl ImageCache {
    pub fn new(cache_dir: Option<PathBuf>) -> Self {
        let (tx_done, rx_done) = mpsc::channel();
        let jobs = Arc::new((
            Mutex::new(JobQueue {
                queue: VecDeque::new(),
            }),
            Condvar::new(),
        ));

        let worker_count = 4;
        for _ in 0..worker_count {
            let jobs_ref = Arc::clone(&jobs);
            let tx = tx_done.clone();
            let dir = cache_dir.clone();
            std::thread::spawn(move || {
                let agent = ureq::Agent::config_builder()
                    .timeout_global(Some(Duration::from_secs(12)))
                    .http_status_as_error(false)
                    .build()
                    .new_agent();

                loop {
                    let url = {
                        let (lock, cv) = &*jobs_ref;
                        let mut guard = lock.lock().unwrap();
                        while guard.queue.is_empty() {
                            guard = cv.wait(guard).unwrap();
                        }
                        guard.queue.pop_front()
                    };
                    let Some(url) = url else { continue };
                    let image = fetch_and_decode(&agent, &dir, &url);
                    let _ = tx.send(LoadedImage { url, image });
                }
            });
        }

        Self {
            textures: HashMap::new(),
            in_flight: HashSet::new(),
            tx_done,
            rx_done,
            jobs,
        }
    }

    /// Drains completed downloads into egui GPU textures. Call once per frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut uploaded = false;
        while let Ok(msg) = self.rx_done.try_recv() {
            self.in_flight.remove(&msg.url);
            let handle = msg
                .image
                .map(|img| ctx.load_texture(&msg.url, img, TextureOptions::LINEAR));
            self.textures.insert(msg.url, handle);
            uploaded = true;
        }
        if uploaded {
            ctx.request_repaint();
        }
    }

    pub fn get(&mut self, url: &str) -> Option<&TextureHandle> {
        if let Some(entry) = self.textures.get(url) {
            return entry.as_ref();
        }
        if !self.in_flight.contains(url) {
            self.in_flight.insert(url.to_string());
            let (lock, cv) = &*self.jobs;
            if let Ok(mut guard) = lock.lock() {
                guard.queue.push_back(url.to_string());
                cv.notify_one();
            }
        }
        let _ = &self.tx_done;
        None
    }
}
