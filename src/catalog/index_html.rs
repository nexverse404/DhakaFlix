//! Parser for Apache and nginx style HTTP directory indexes.
//!
//! The mirror pages are plain HTTP listings. The parser does not depend on a
//! particular server: it reads anchors, ignores navigation links, and picks up
//! sizes and dates when the listing shows them.

use super::tree::{parse_size, parse_stamp};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListingEntry {
    Dir { name: String },
    File { name: String, size_bytes: u64, modified: u64 },
}

/// Parses one HTML directory page into immediate children.
#[must_use]
pub fn parse_directory_index(html: &str) -> Vec<ListingEntry> {
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let lower_bytes = lower.as_bytes();
    let mut out: Vec<ListingEntry> = Vec::new();
    let mut pos = 0_usize;

    while pos + 2 < bytes.len() {
        let Some(rel) = find_anchor_start(&lower_bytes[pos..]) else { break };
        let tag_start = pos + rel;
        let Some(tag_end_rel) = lower_bytes[tag_start..].iter().position(|&b| b == b'>') else { break };
        let tag_end = tag_start + tag_end_rel;
        let tag = &html[tag_start..tag_end];
        let Some(href) = attribute(tag, "href") else {
            pos = tag_end + 1;
            continue;
        };
        let Some(close_rel) = lower[tag_end + 1..].find("</a>") else { break };
        let anchor_end = tag_end + 1 + close_rel;
        let anchor_html = &html[tag_end + 1..anchor_end];
        let anchor_text = decode_entities(&strip_tags(anchor_html)).trim().to_owned();
        pos = anchor_end + 4;

        let Some(href_path) = clean_href(&href) else { continue };
        let decoded = percent_decode(href_path.trim_end_matches('/'));
        let raw_name = if anchor_text.trim_end_matches('/').trim().is_empty() {
            decoded.trim().to_owned()
        } else {
            anchor_text.trim_end_matches('/').trim().to_owned()
        };
        let Some(name) = clean_name(&raw_name) else { continue };
        let is_dir = href_path.ends_with('/') || anchor_text.ends_with('/');
        if is_dir {
            if name.eq_ignore_ascii_case("parent directory") || name.eq_ignore_ascii_case("parent") {
                continue;
            }
            if !out.iter().any(|entry| matches!(entry, ListingEntry::Dir { name: existing } if existing == &name)) {
                out.push(ListingEntry::Dir { name });
            }
        } else {
            // Text after the anchor, up to the line end, holds date and size.
            let tail_end = html[pos..].find(['\n', '\r']).map_or(html.len(), |n| pos + n);
            let tail_raw = &html[pos..tail_end.min(html.len())];
            let tail = decode_entities(&strip_tags(tail_raw));
            let modified = parse_listing_date(&tail);
            let size_bytes = parse_listing_size(&tail);
            if !out.iter().any(|entry| matches!(entry, ListingEntry::File { name: existing, .. } if existing == &name)) {
                out.push(ListingEntry::File { name, size_bytes, modified });
            }
        }
    }
    out
}

/// Validates one file or folder name from a remote listing.
/// Rejects path separators, control characters, hidden names and huge names.
fn clean_name(raw: &str) -> Option<String> {
    let name = raw.trim().trim_end_matches('/').trim();
    if name.is_empty() || name == "." || name == ".." || name.starts_with('.') {
        return None;
    }
    if name.len() > 512 || name.chars().any(|ch| ch == '/' || ch == '\\' || ch == '\0' || ch.is_control()) {
        return None;
    }
    Some(name.to_owned())
}

fn find_anchor_start(bytes: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i + 2 <= bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'a' && bytes.get(i + 2).is_some_and(u8::is_ascii_whitespace) {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn attribute(tag: &str, wanted: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i + wanted.len() < bytes.len() {
        if &bytes[i..i + wanted.len()] == wanted.as_bytes() {
            let before_ok = i == 0 || bytes[i - 1].is_ascii_whitespace();
            let mut j = i + wanted.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if before_ok && bytes.get(j) == Some(&b'=') {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                let quote = *bytes.get(j)?;
                if quote == b'"' || quote == b'\'' {
                    let start = j + 1;
                    let end = tag[start..].find(char::from(quote)).map_or(tag.len(), |n| start + n);
                    return Some(tag[start..end].to_owned());
                }
                let end = tag[j..].find(|c: char| c.is_whitespace() || c == '>').map_or(tag.len(), |n| j + n);
                return Some(tag[j..end].to_owned());
            }
        }
        i += 1;
    }
    None
}

/// Returns `None` for links that are not immediate children (parent, sort, absolute).
fn clean_href(href: &str) -> Option<&str> {
    let href = href.trim();
    if href.is_empty()
        || href.starts_with(['?', '#', '/', '\\'])
        || href.starts_with("..")
        || href.contains("://")
        || href.to_ascii_lowercase().starts_with("mailto:")
        || href.to_ascii_lowercase().starts_with("javascript:")
    {
        return None;
    }
    let end = href.find(['?', '#']).unwrap_or(href.len());
    let path = &href[..end];
    if path.is_empty() {
        None
    } else {
        Some(path)
    }
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Decodes the small HTML entity set that appears in directory listings.
#[must_use]
pub fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let Some(end) = rest.find(';').filter(|&end| end <= 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let replacement = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        if let Some(ch) = replacement {
            out.push(ch);
            rest = &rest[end + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Decodes `%20` and `%5B`; `+` stays a plus sign because this is a URL path.
#[must_use]
pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((high << 4) | low);
                i += 3;
                continue;
            }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn parse_listing_date(text: &str) -> u64 {
    let bytes = text.as_bytes();
    // ISO: 2019-08-29 18:11. Operate on bytes so non-ASCII text can never
    // make a string slice start inside a UTF-8 character.
    if bytes.len() >= 16 {
        for b in bytes.windows(16) {
            if b[4] == b'-' && b[7] == b'-' && b[10] == b' ' && b[13] == b':'
                && b[..4].iter().all(u8::is_ascii_digit)
                && b[5..7].iter().all(u8::is_ascii_digit)
                && b[8..10].iter().all(u8::is_ascii_digit)
            {
                let stamp = parse_stamp(&String::from_utf8_lossy(b));
                if stamp > 0 {
                    return stamp;
                }
            }
        }
    }
    // Apache: 29-Aug-2019 18:11
    let toks: Vec<&str> = text.split_whitespace().collect();
    for (idx, token) in toks.iter().enumerate() {
        let parts: Vec<&str> = token.split('-').collect();
        if parts.len() == 3 && parts[0].len() <= 2 && parts[2].len() == 4
            && let Some(month) = month_number(parts[1])
                && let (Ok(day), Ok(year)) = (parts[0].parse::<u64>(), parts[2].parse::<u64>()) {
                    let time = toks.get(idx + 1).copied().unwrap_or("00:00");
                    let hour = time.split(':').next().and_then(|h| h.parse::<u64>().ok()).unwrap_or(0);
                    let minute = time.split(':').nth(1).and_then(|m| m.parse::<u64>().ok()).unwrap_or(0);
                    return year * 100_000_000 + month * 1_000_000 + day * 10_000 + hour * 100 + minute;
                }
    }
    0
}

fn month_number(name: &str) -> Option<u64> {
    let lower = name.to_ascii_lowercase();
    let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    months.iter().position(|m| lower.starts_with(m)).map(|i| i as u64 + 1)
}

fn parse_listing_size(text: &str) -> u64 {
    let toks: Vec<&str> = text.split_whitespace().collect();
    let Some(last) = toks.last() else { return 0 };
    if last.contains(':') || last.contains('-') || last.chars().all(char::is_alphabetic) {
        return 0;
    }
    let cleaned = last.trim_end_matches('B').trim_end_matches('b');
    if cleaned.is_empty() || !cleaned.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return 0;
    }
    if cleaned.len() == 4 && cleaned.chars().all(|c| c.is_ascii_digit()) {
        // A bare four digit number is more likely a year than a byte count.
        return 0;
    }
    parse_size(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_entities_and_percent_escapes() {
        assert_eq!(decode_entities("Tom &amp; Jerry &#39;24 &lt;3"), "Tom & Jerry '24 <3");
        assert_eq!(percent_decode("A%20B%5B1080p%5D%2B.mkv"), "A B[1080p]+.mkv");
    }

    #[test]
    fn parses_apache_listing() {
        let html = r#"<html><body><h1>Index of /DHAKA-FLIX-7/Movies</h1>
<pre><a href="?C=N;O=D">Name</a>                    Last modified       Size
<hr><a href="/DHAKA-FLIX-7/">Parent Directory</a>                             -
<a href="Avatar%20(2009)/">Avatar (2009)/</a>            2019-08-29 18:11        -
<a href="Avatar%20(2009)%20%5B3D%5D.mp4">Avatar (2009) [3D].mp4</a> 2019-08-29 18:11  2.3G
<a href="Tom%20%26%20Jerry.mkv">Tom &amp; Jerry.mkv</a>      2020-01-02 03:04  700M
</pre></body></html>"#;
        let entries = parse_directory_index(html);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0], ListingEntry::Dir { name: "Avatar (2009)".to_owned() });
        assert_eq!(
            entries[1],
            ListingEntry::File {
                name: "Avatar (2009) [3D].mp4".to_owned(),
                size_bytes: (2.3 * 1_073_741_824.0) as u64,
                modified: 201_908_291_811
            }
        );
        assert!(matches!(&entries[2], ListingEntry::File { name, modified, .. } if name == "Tom & Jerry.mkv" && *modified == 202_001_020_304));
    }

    #[test]
    fn unicode_text_does_not_panic_date_parser() {
        let html = "<html><body><a href=\"Film%20%C3%A9.mkv\">Film é.mkv</a>  ééééééé 2019-08-29 18:11 1.5G\n</body></html>";
        let entries = parse_directory_index(html);
        assert_eq!(entries.len(), 1);
        assert!(matches!(&entries[0], ListingEntry::File { name, .. } if name == "Film é.mkv"));
        assert_eq!(parse_listing_date("éééééééé 2019-08-29 18:11"), 201_908_291_811);
        assert_eq!(parse_listing_date("2019-08-29 18:11"), 201_908_291_811);
    }

    #[test]
    fn rejects_unsafe_names() {
        let html = "<html><body>\
            <a href=\"x/\">x/../../secret/</a>\n\
            <a href=\"ok/\">Movies/</a>\n\
            <a href=\"f.mkv\">a\\b.mkv</a>\n\
            <a href=\"g.mkv\">good.mkv</a>\n\
            </body></html>";
        let entries = parse_directory_index(html);
        assert_eq!(entries.len(), 2);
        assert!(matches!(&entries[0], ListingEntry::Dir { name } if name == "Movies"));
        assert!(matches!(&entries[1], ListingEntry::File { name, .. } if name == "good.mkv"));
        let long = format!("<a href=\"x\">{}</a>", "a".repeat(600));
        assert!(!parse_directory_index(&long).iter().any(|e| matches!(e, ListingEntry::File { .. })));
    }

    #[test]
    fn parses_nginx_listing() {
        let html = r#"<html><body><h1>Index of /anime/</h1>
<a href="../">../</a>
<a href="Season%201/">Season 1/</a>                         29-Aug-2019 18:11       -
<a href="Show%20S01E01.mkv">Show S01E01.mkv</a>              29-Aug-2019 18:11    1.5G
</body></html>"#;
        let entries = parse_directory_index(html);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0], ListingEntry::Dir { name: "Season 1".to_owned() });
        assert_eq!(
            entries[1],
            ListingEntry::File {
                name: "Show S01E01.mkv".to_owned(),
                size_bytes: (1.5 * 1_073_741_824.0) as u64,
                modified: 201_908_291_811
            }
        );
    }
}
