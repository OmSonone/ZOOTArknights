//! Local Depot screenshot OCR bridge using `server/depotOcr.mjs` (`@arkntools/depot-recognition`).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum OcrError {
    #[error("could not locate server/depotOcr.mjs in the workspace")]
    ScriptNotFound,
    #[error("no image files were provided")]
    NoImages,
    #[error("Node.js is required for local depot OCR: {0}")]
    NodeUnavailable(String),
    #[error("{0}")]
    Failed(String),
}

pub fn discover_ocr_script() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors().take(6) {
            candidates.push(
                ancestor
                    .join("apps")
                    .join("web")
                    .join("server")
                    .join("depotOcr.mjs"),
            );
            candidates.push(ancestor.join("server").join("depotOcr.mjs"));
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        for ancestor in exe_dir.ancestors().take(7) {
            candidates.push(
                ancestor
                    .join("apps")
                    .join("web")
                    .join("server")
                    .join("depotOcr.mjs"),
            );
            candidates.push(ancestor.join("server").join("depotOcr.mjs"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Runs `@arkntools/depot-recognition` via Node.js on the provided screenshot paths.
pub fn recognize_depot_screenshots(
    image_paths: &[PathBuf],
) -> Result<BTreeMap<String, i64>, OcrError> {
    if image_paths.is_empty() {
        return Err(OcrError::NoImages);
    }
    let script_path = discover_ocr_script().ok_or(OcrError::ScriptNotFound)?;
    let repo_root = script_path
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));

    let js = r#"
import fs from "node:fs";
import { pathToFileURL } from "node:url";
const payload = JSON.parse(fs.readFileSync(0, "utf8"));
const { recognizeDepot } = await import(pathToFileURL(payload.ocrPath).href);
const buffers = payload.files.map((f) => fs.readFileSync(f));
const items = await recognizeDepot(buffers);
process.stdout.write(JSON.stringify({ items }));
"#;

    let mut child = Command::new("node")
        .arg("--input-type=module")
        .arg("-e")
        .arg(js)
        .current_dir(repo_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| OcrError::NodeUnavailable(e.to_string()))?;

    let input_json = serde_json::json!({
        "ocrPath": script_path.to_string_lossy(),
        "files": image_paths.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>(),
    })
    .to_string();

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(input_json.as_bytes())
            .map_err(|e| OcrError::Failed(e.to_string()))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|e| OcrError::Failed(e.to_string()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let msg = if stderr.is_empty() {
            "Depot OCR failed.".to_string()
        } else {
            stderr
        };
        return Err(OcrError::Failed(msg));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout).map_err(|e| OcrError::Failed(e.to_string()))?;

    let mut result = BTreeMap::new();
    if let Some(obj) = parsed.get("items").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(n) = v.as_i64()
                && n > 0
            {
                result.insert(k.clone(), n);
            }
        }
    }
    Ok(result)
}
