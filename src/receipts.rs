//! Recent group receipts from `~/.local/share/lobby/group-receipts`.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptInfo {
    pub name: String,
    pub modified: u64,
    pub preview: String,
}

/// List the most recently modified regular files in `dir` (newest first).
/// Missing directories yield an empty list; I/O errors per file are skipped.
pub fn list_recent(dir: &Path, limit: usize) -> Vec<ReceiptInfo> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items: Vec<(u64, String, std::path::PathBuf)> = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let modified =
            meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let name = entry.file_name().to_string_lossy().into_owned();
        items.push((modified, name, path));
    }
    items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    items.truncate(limit);
    items
        .into_iter()
        .map(|(modified, name, path)| {
            let preview = fs::read(&path)
                .ok()
                .map(|bytes| {
                    let text = String::from_utf8_lossy(&bytes);
                    let one_line: String = text
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ")
                        .chars()
                        .take(160)
                        .collect();
                    one_line
                })
                .unwrap_or_default();
            ReceiptInfo { name, modified, preview }
        })
        .collect()
}

/// Render a compact UTC timestamp for a unix second count (YYYY-MM-DD HH:MM).
pub fn format_unix_utc(secs: u64) -> String {
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (h, m) = (rem / 3600, (rem % 3600) / 60);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mth = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mth <= 2 { y + 1 } else { y };
    format!("{y:04}-{mth:02}-{d:02} {h:02}:{m:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc() {
        assert_eq!(format_unix_utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(format_unix_utc(1_700_000_000), "2023-11-14 22:13 UTC");
    }

    #[test]
    fn lists_newest_first_and_caps() {
        let dir = std::env::temp_dir().join(format!("lobby-hub-receipts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for i in 0..7 {
            fs::write(dir.join(format!("r{i}.json")), format!("{{\"n\":{i}}}")).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let got = list_recent(&dir, 5);
        assert_eq!(got.len(), 5);
        assert!(got[0].name.starts_with("r6"));
        assert!(got[0].preview.contains("\"n\":6"));
        assert!(list_recent(&dir.join("missing"), 5).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
