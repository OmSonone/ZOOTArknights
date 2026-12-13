use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct EnvConfig {
    supabase_url: Option<String>,
    supabase_anon_key: Option<String>,
    cdn_base: Option<String>,
    data_base_url: Option<String>,
}

fn parse_env(text: &str) -> EnvConfig {
    let mut cfg = EnvConfig::default();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let v = v
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .trim()
            .to_string();
        if v.is_empty() {
            continue;
        }
        match k {
            "VITE_SUPABASE_URL" | "ZOOT_SUPABASE_URL" => cfg.supabase_url = Some(v),
            "VITE_SUPABASE_ANON_KEY" | "ZOOT_SUPABASE_ANON_KEY" => cfg.supabase_anon_key = Some(v),
            "VITE_CDN_BASE" | "ZOOT_CDN_BASE" => cfg.cdn_base = Some(v),
            "VITE_DATA_BASE_URL" | "ZOOT_DATA_BASE_URL" => cfg.data_base_url = Some(v),
            _ => {}
        }
    }
    cfg
}

fn env_nonempty(keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        std::env::var(k)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    })
}

fn main() {
    for var in [
        "ZOOT_SUPABASE_URL",
        "VITE_SUPABASE_URL",
        "ZOOT_SUPABASE_ANON_KEY",
        "VITE_SUPABASE_ANON_KEY",
        "ZOOT_CDN_BASE",
        "VITE_CDN_BASE",
        "ZOOT_DATA_BASE_URL",
        "VITE_DATA_BASE_URL",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }

    let mut url = env_nonempty(&["ZOOT_SUPABASE_URL", "VITE_SUPABASE_URL"]);
    let mut key = env_nonempty(&["ZOOT_SUPABASE_ANON_KEY", "VITE_SUPABASE_ANON_KEY"]);
    let mut cdn_base = env_nonempty(&["ZOOT_CDN_BASE", "VITE_CDN_BASE"]);
    let mut data_base = env_nonempty(&["ZOOT_DATA_BASE_URL", "VITE_DATA_BASE_URL"]);

    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root_candidates: Vec<PathBuf> = Path::new(&manifest)
            .ancestors()
            .take(5)
            .map(Path::to_path_buf)
            .collect();
        for root in root_candidates {
            for file in [".env.local", ".env"] {
                let candidate = root.join(file);
                if candidate.is_file() {
                    println!("cargo:rerun-if-changed={}", candidate.display());
                    if let Ok(text) = fs::read_to_string(&candidate) {
                        let parsed = parse_env(&text);
                        url = url.or(parsed.supabase_url);
                        key = key.or(parsed.supabase_anon_key);
                        cdn_base = cdn_base.or(parsed.cdn_base);
                        data_base = data_base.or(parsed.data_base_url);
                    }
                }
            }
        }
    }

    if let (Some(u), Some(k)) = (url, key) {
        println!(
            "cargo:rustc-env=ZOOT_BUNDLED_SUPABASE_URL={}",
            u.trim_end_matches('/')
        );
        println!("cargo:rustc-env=ZOOT_BUNDLED_SUPABASE_ANON_KEY={k}");
    }
    if let Some(cdn) = cdn_base {
        println!(
            "cargo:rustc-env=ZOOT_BUNDLED_CDN_BASE={}",
            cdn.trim_end_matches('/')
        );
    }
    if let Some(db) = data_base {
        println!(
            "cargo:rustc-env=ZOOT_BUNDLED_DATA_BASE_URL={}",
            db.trim_end_matches('/')
        );
    }
}
