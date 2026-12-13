use std::fs;
use std::path::{Path, PathBuf};

fn parse_env(text: &str) -> (Option<String>, Option<String>) {
    let mut url = None;
    let mut key = None;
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
        if k == "VITE_SUPABASE_URL" || k == "ZOOT_SUPABASE_URL" {
            url = Some(v);
        } else if k == "VITE_SUPABASE_ANON_KEY" || k == "ZOOT_SUPABASE_ANON_KEY" {
            key = Some(v);
        }
    }
    (url, key)
}

fn main() {
    for var in [
        "ZOOT_SUPABASE_URL",
        "VITE_SUPABASE_URL",
        "ZOOT_SUPABASE_ANON_KEY",
        "VITE_SUPABASE_ANON_KEY",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }

    let mut url = std::env::var("ZOOT_SUPABASE_URL")
        .ok()
        .or_else(|| std::env::var("VITE_SUPABASE_URL").ok())
        .filter(|s| !s.trim().is_empty());
    let mut key = std::env::var("ZOOT_SUPABASE_ANON_KEY")
        .ok()
        .or_else(|| std::env::var("VITE_SUPABASE_ANON_KEY").ok())
        .filter(|s| !s.trim().is_empty());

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
                    if (url.is_none() || key.is_none())
                        && let Ok(text) = fs::read_to_string(&candidate)
                    {
                        let (u, k) = parse_env(&text);
                        if url.is_none() {
                            url = u;
                        }
                        if key.is_none() {
                            key = k;
                        }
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
}
