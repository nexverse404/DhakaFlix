//! The intermediate tree shared by the bundled snapshot and live crawls.

/// One folder in a listing. `path` is relative to the mirror root and is not
/// URL-encoded.
#[derive(Clone, Debug, Default)]
pub struct RawDir {
    pub name: String,
    pub path: String,
    pub dirs: Vec<usize>,
    pub files: Vec<RawFile>,
}

#[derive(Clone, Debug, Default)]
pub struct RawFile {
    pub name: String,
    pub size_bytes: u64,
    /// Sortable `YYYYMMDDHHMM`, or 0 when unknown.
    pub modified: u64,
}

#[derive(Clone, Debug, Default)]
pub struct RawTree {
    pub dirs: Vec<RawDir>,
    pub roots: Vec<usize>,
    /// Root URL from a snapshot line (`http://...`), when the tree came from one.
    pub source_url: Option<String>,
}

impl RawTree {
    pub fn add_root(&mut self, name: &str) -> usize {
        let idx = self.dirs.len();
        self.dirs.push(RawDir {
            name: name.to_owned(),
            path: name.to_owned(),
            dirs: Vec::new(),
            files: Vec::new(),
        });
        self.roots.push(idx);
        idx
    }

    pub fn add_dir(&mut self, parent: usize, name: &str) -> usize {
        let idx = self.dirs.len();
        let path = format!("{}/{}", self.dirs[parent].path, name);
        self.dirs.push(RawDir {
            name: name.to_owned(),
            path,
            dirs: Vec::new(),
            files: Vec::new(),
        });
        self.dirs[parent].dirs.push(idx);
        idx
    }
}

/// Parses the supplied DhakaFlix tree snapshot. Each `http://` root line starts
/// a new mirror; `+--` and `\--` lines are folders (trailing `/`) or files.
#[must_use]
pub fn parse_snapshot(text: &str) -> Vec<RawTree> {
    let mut trees: Vec<RawTree> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new(); // (depth, dir idx)

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.starts_with("http://") || line.starts_with("https://") {
            trees.push(RawTree { source_url: Some(line.trim().to_owned()), ..RawTree::default() });
            stack.clear();
            continue;
        }
        let Some(tree) = trees.last_mut() else { continue };
        let Some((prefix, rest)) = split_branch(line) else { continue };
        let depth = prefix.chars().count() / 4;
        let rest = rest.trim_end();
        if rest.is_empty() {
            continue;
        }

        while stack.last().is_some_and(|&(d, _)| d >= depth) {
            stack.pop();
        }
        let parent = stack.last().map(|&(_, idx)| idx);

        if let Some(name) = rest.strip_suffix('/') {
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            let idx = match parent {
                Some(parent) if parent < tree.dirs.len() => tree.add_dir(parent, name),
                _ if depth == 0 => tree.add_root(name),
                _ => continue,
            };
            stack.push((depth, idx));
        } else {
            let Some(parent) = parent else { continue };
            if parent >= tree.dirs.len() {
                continue;
            }
            let (name, meta) = split_file_meta(rest);
            if name.is_empty() {
                continue;
            }
            let (size_bytes, modified) = parse_meta(meta);
            tree.dirs[parent].files.push(RawFile {
                name: name.to_owned(),
                size_bytes,
                modified,
            });
        }
    }
    trees
}

/// Splits `|   +-- Name` into (`"|   "`, `"Name"`).
fn split_branch(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 4 <= bytes.len() {
        if &bytes[i..i + 4] == b"+-- " {
            return Some((&line[..i], &line[i + 4..]));
        }
        if &bytes[i..i + 4] == b"\\-- " {
            return Some((&line[..i], &line[i + 4..]));
        }
        i += 1;
    }
    None
}

/// `Name.mkv  [1.68 GB, 2019-08-29 18:11]` -> `("Name.mkv", "1.68 GB, 2019-08-29 18:11")`.
fn split_file_meta(rest: &str) -> (&str, &str) {
    if let Some(inner) = rest.strip_suffix(']') {
        if let Some(pos) = inner.rfind("  [") {
            let name = inner[..pos].trim_end();
            let meta = &inner[pos + 3..];
            return (name, meta);
        }
        // Some files use a single separating space.
        if let Some(pos) = inner.rfind('[')
            && pos > 0 && inner[..pos].ends_with(' ') {
                return (inner[..pos].trim_end(), &inner[pos + 1..]);
            }
    }
    (rest.trim(), "")
}

fn parse_meta(meta: &str) -> (u64, u64) {
    let mut parts = meta.split(", ");
    let size = parts.next().map_or(0, parse_size);
    let modified = parts.next().map_or(0, parse_stamp);
    (size, modified)
}

/// Accepts `1.68 GB`, `238.9 MB`, `88 KB` and plain byte counts.
#[must_use]
pub fn parse_size(text: &str) -> u64 {
    let text = text.trim();
    let split = text.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(text.len());
    let number = text[..split].trim().parse::<f64>().unwrap_or(0.0);
    let unit = text[split..].trim().to_ascii_lowercase();
    let multiplier: f64 = match unit.as_str() {
        "tb" | "t" | "tib" => 1_099_511_627_776.0,
        "gb" | "g" | "gib" => 1_073_741_824.0,
        "mb" | "m" | "mib" => 1_048_576.0,
        "kb" | "k" | "kib" => 1024.0,
        _ => 1.0,
    };
    if number.is_finite() && number > 0.0 {
        (number * multiplier).round() as u64
    } else {
        0
    }
}

/// `2019-08-29 18:11` becomes `201908291811`.
#[must_use]
pub fn parse_stamp(text: &str) -> u64 {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    if digits.len() >= 12 {
        digits[..12].parse().unwrap_or(0)
    } else {
        0
    }
}

/// Formats a stamp as `29 Aug 2019` for the interface.
#[must_use]
#[allow(dead_code)]
pub fn format_stamp(stamp: u64) -> String {
    if stamp < 10_000_000_000 {
        return String::new();
    }
    let year = stamp / 100_000_000;
    let month = (stamp / 1_000_000) % 100;
    let day = (stamp / 10_000) % 100;
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let month_name = months.get(month.saturating_sub(1) as usize).copied().unwrap_or("");
    format!("{day} {month_name} {year}")
}

/// Formats bytes with one decimal place: `1.68 GB`.
#[must_use]
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes == 0 {
        return "Unknown size".to_owned();
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sizes_and_stamps() {
        assert_eq!(parse_size("1.68 GB"), 1_803_886_264);
        assert_eq!(parse_size("88 KB"), 90_112);
        assert_eq!(parse_stamp("2019-08-29 18:11"), 201_908_291_811);
        assert_eq!(format_stamp(201_908_291_811), "29 Aug 2019");
        assert_eq!(format_size(1_803_886_264), "1.68 GB");
    }

    #[test]
    fn parses_small_snapshot_with_two_roots() {
        // Backslashes are escaped only for Rust; the text mirrors the real format.
        let snapshot = "http://a/ONE//\r\n\
+-- Movies/\r\n\
|   +-- Film (2020)/\r\n\
|   |   +-- Film.2020.1080p.mkv  [1.00 GB, 2020-01-02 03:04]\r\n\
|   |   \\-- a_AL_.jpg  [100 KB, 2020-01-02 03:04]\r\n\
\\-- Shows/\r\n\
http://b/TWO//\r\n\
+-- Anime/\r\n\
|   \\-- Show (TV Series 2019)/\r\n\
|       +-- Season 1/\r\n\
|       |   +-- Show S01E01.mkv  [100 MB, 2019-05-06 07:08]\r\n\
|       \\-- a_AL_.jpg  [50 KB, 2019-05-06 07:08]\r\n";
        let trees = parse_snapshot(snapshot);
        assert_eq!(trees.len(), 2);
        assert_eq!(trees[0].roots.len(), 2);
        assert_eq!(trees[0].dirs[1].name, "Film (2020)");
        assert_eq!(trees[0].dirs[1].path, "Movies/Film (2020)");
        assert_eq!(trees[0].dirs[1].files.len(), 2);
        assert_eq!(trees[0].dirs[1].files[0].name, "Film.2020.1080p.mkv");
        assert_eq!(trees[0].dirs[1].files[0].size_bytes, 1_073_741_824);
        assert_eq!(trees[1].dirs[2].path, "Anime/Show (TV Series 2019)/Season 1");
        assert_eq!(trees[1].dirs[2].files[0].name, "Show S01E01.mkv");
    }
}
