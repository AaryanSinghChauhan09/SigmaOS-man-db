// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! man-db — manual page database: index, lookup, and rendering.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ManPage {
    pub name: String,
    pub section: String,
    pub description: String,
    pub path: PathBuf,
}

#[derive(Debug)]
pub enum ManError {
    Io(io::Error),
    Parse(String),
}

impl std::fmt::Display for ManError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ManError::Io(e) => write!(f, "{e}"),
            ManError::Parse(m) => write!(f, "{m}"),
        }
    }
}
impl std::error::Error for ManError {}
impl From<io::Error> for ManError {
    fn from(e: io::Error) -> Self {
        ManError::Io(e)
    }
}

/// Read a man page file, transparently decompressing `.gz`.
fn read_page(path: &Path) -> io::Result<String> {
    if path.extension().is_some_and(|e| e == "gz") {
        let f = fs::File::open(path)?;
        let mut d = flate2::read::GzDecoder::new(f);
        let mut s = String::new();
        d.read_to_string(&mut s)?;
        Ok(s)
    } else {
        fs::read_to_string(path)
    }
}

/// Parse the `.TH` title line and `.SH NAME` section of a man page.
pub fn parse_page(path: &Path) -> Result<ManPage, ManError> {
    let data = read_page(path)?;
    let mut name = String::new();
    let mut section = String::new();
    let mut description = String::new();

    for line in data.lines() {
        let t = line.trim();
        if t.starts_with(".TH ") {
            // .TH TITLE SECTION DATE SOURCE MANUAL
            let parts: Vec<&str> = t
                .strip_prefix(".TH ")
                .unwrap_or(t)
                .split_whitespace()
                .collect();
            if !parts.is_empty() {
                name = parts[0].trim_matches('"').to_string();
            }
            if parts.len() > 1 {
                section = parts[1]
                    .trim_matches(|c: char| !c.is_ascii_digit())
                    .to_string();
            }
        } else if t == ".SH NAME" {
            // next non-empty, non-macro lines hold "name \- description"
            let mut seen = false;
            for l in data.lines().skip_while(|l| l.trim() != ".SH NAME").skip(1) {
                let lt = l.trim();
                if lt.starts_with(".SH") || lt.starts_with(".SS") {
                    break;
                }
                if lt.is_empty() || lt.starts_with('.') {
                    continue;
                }
                // unescape roff: \- -> -, \& -> nothing
                let clean = lt.replace("\\-", "-").replace("\\&", "");
                if let Some((n, d)) = clean.split_once(' ') {
                    let n = n.trim();
                    let d = d.trim().trim_start_matches('-').trim();
                    if !n.is_empty() {
                        if name.is_empty() {
                            name = n.to_string();
                        }
                        description = d.to_string();
                        seen = true;
                        break;
                    }
                }
            }
            if !seen && !name.is_empty() {
                // derive name from filename
            }
        }
    }
    if name.is_empty() {
        // fall back to filename stem
        name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    if section.is_empty() {
        // parent dir is conventionally man<N> — strip the "man" prefix
        section = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|s| {
                let s = s.to_string_lossy();
                s.strip_prefix("man")
                    .filter(|r| !r.is_empty())
                    .unwrap_or(&s)
                    .to_string()
            })
            .unwrap_or_default();
    }
    // lowercase name for lookup
    Ok(ManPage {
        name: name.to_lowercase(),
        section,
        description,
        path: path.to_path_buf(),
    })
}

/// Build an index: name(section) -> ManPage over all files in `roots`.
pub fn build_index(roots: &[PathBuf]) -> io::Result<BTreeMap<String, ManPage>> {
    let mut idx = BTreeMap::new();
    for root in roots {
        index_dir(root, &mut idx)?;
    }
    Ok(idx)
}

fn index_dir(dir: &Path, idx: &mut BTreeMap<String, ManPage>) -> io::Result<()> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Ok(());
    };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            index_dir(&p, idx)?;
        } else if ft.is_file() {
            // man pages: manN/name.N[.gz] or catN; accept only plausible names
            let fname = p.file_name().unwrap_or_default().to_string_lossy();
            let plausible = fname.ends_with(".gz")
                && fname[..fname.len().saturating_sub(3)]
                    .rsplit('.')
                    .next()
                    .is_some_and(|s| {
                        matches!(
                            s,
                            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "l" | "n" | "o"
                        )
                    })
                || fname.rsplit('.').next().is_some_and(|s| {
                    matches!(
                        s,
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "l" | "n" | "o"
                    )
                });
            if !plausible {
                continue;
            }
            if let Ok(page) = parse_page(&p) {
                if page.description.is_empty() && page.name.is_empty() {
                    continue;
                }
                let key = format!("{}({})", page.name, page.section);
                idx.entry(key).or_insert(page);
            }
        }
    }
    Ok(())
}

/// whatis/apropos search over the index.
pub fn search<'a>(idx: &'a BTreeMap<String, ManPage>, needle: &str) -> Vec<&'a ManPage> {
    let n = needle.to_lowercase();
    idx.values()
        .filter(|p| p.name.to_lowercase().contains(&n) || p.description.to_lowercase().contains(&n))
        .collect()
}

/// Look up `name` in the index, preferring exact name match then any section.
pub fn lookup<'a>(
    idx: &'a BTreeMap<String, ManPage>,
    name: &str,
    section: Option<&str>,
) -> Option<&'a ManPage> {
    if let Some(sec) = section {
        // man -s N name: only that section is eligible — no cross-section
        // fallback (real man reports "No manual entry" instead)
        return idx.get(&format!("{name}({sec})"));
    }
    // exact any-section, then any page with this name
    for p in idx.values() {
        if p.name == name {
            return Some(p);
        }
    }
    None
}

/// Render a man page to plain text: strip roff requests, handle the
/// common macros (.SH .SS .TP .B .I .BR .nf .fi .sp .br .PP), unescape.
pub fn render(path: &Path) -> io::Result<String> {
    let data = read_page(path)?;
    let mut out = String::new();
    let mut no_fill = false;
    let mut pending_blank = false;
    for raw in data.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let t = line.trim();
        if t.starts_with('.') {
            let req = t
                .strip_prefix('.')
                .unwrap_or(t)
                .split_whitespace()
                .next()
                .unwrap_or("");
            match req {
                "SH" | "SS" | "H" | "HP" => {
                    if !out.is_empty() && !out.ends_with("\n\n") {
                        out.push('\n');
                    }
                    // rest of line is the heading text
                    let heading = unescape(
                        t.strip_prefix('.')
                            .unwrap_or(t)
                            .split_once(' ')
                            .map(|(_, r)| r)
                            .unwrap_or(""),
                    );
                    out.push_str(&format!("\n{}\n", heading.trim().to_uppercase()));
                    out.push('\n');
                    pending_blank = false;
                }
                "TP" | "PP" | "IP" | "LP" | "P" => {
                    if !out.is_empty() && !out.ends_with("\n\n") {
                        out.push_str("\n\n");
                    }
                }
                "sp" => out.push('\n'),
                "br" => out.push('\n'),
                "nf" => no_fill = true,
                "fi" => no_fill = false,
                "B" | "I" | "BI" | "IR" | "RI" | "BR" | "RB" | "TH" | "TF" => {
                    // inline font macros mid-line are handled below; a line
                    // that is ONLY a font macro still needs its args emitted
                    let rest = t
                        .strip_prefix('.')
                        .unwrap_or(t)
                        .split_once(' ')
                        .map(|(_, r)| r)
                        .unwrap_or("");
                    if !rest.trim().is_empty() {
                        emit_text(&mut out, &unescape(rest), no_fill);
                    }
                }
                "RS" | "RE" | "in" | "ti" | "ll" | "pl" | "po" | "ps" | "vs" | "ft" | "fam"
                | "ad" | "na" | "hy" | "nh" | "ce" | "ul" | "cu" | "eo" | "ec" | "ig" | "so"
                | "nx" | "ex" | "ds" | "as" | "rm" | "nr" | "rr" | "ie" | "el" | "if" | "am"
                | "de" => {}
                _ => {}
            }
            continue;
        }
        if t.is_empty() {
            if !no_fill {
                pending_blank = true;
            }
            continue;
        }
        // drop lines that are pure groff escape/string sequences
        if t.starts_with("\\*(") || t.starts_with("\\c") || t.starts_with("\\$") {
            continue;
        }
        let text = unescape(t);
        if pending_blank && !no_fill && !out.ends_with("\n\n") {
            out.push('\n');
        }
        pending_blank = false;
        emit_text(&mut out, &text, no_fill);
    }
    // collapse 3+ newlines
    let mut res = String::with_capacity(out.len());
    let mut nl = 0;
    for c in out.chars() {
        if c == '\n' {
            nl += 1;
            if nl <= 2 {
                res.push(c);
            }
        } else {
            nl = 0;
            res.push(c);
        }
    }
    Ok(res.trim().to_string() + "\n")
}

fn emit_text(out: &mut String, text: &str, no_fill: bool) {
    if no_fill {
        out.push_str(text);
        out.push('\n');
    } else {
        out.push_str(text);
        out.push(' ');
    }
}

/// Unescape common roff sequences.
fn unescape(s: &str) -> String {
    let mut r = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('*') => {
                    // \*(xx string reference — consume the (name) part
                    if chars.peek() == Some(&'(') {
                        chars.next();
                        for c2 in chars.by_ref() {
                            if c2 == ')' {
                                break;
                            }
                        }
                    }
                }
                Some('$') => r.push(' '),
                Some('"') => return r, // roff comment: rest of line ignored
                Some('\\') => r.push('\\'),
                Some('-') => r.push('-'),
                Some('&') => {}
                Some(' ') => r.push(' '),
                Some(other) => {
                    r.push('\\');
                    r.push(other);
                }
                None => r.push('\\'),
            }
        } else {
            r.push(c);
        }
    }
    r
}

/// Default manpath roots.
pub fn default_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(p) = std::env::var("MANPATH") {
        for p in p.split(':') {
            if !p.is_empty() {
                roots.push(PathBuf::from(p));
            }
        }
    }
    for c in ["/usr/share/man", "/usr/local/share/man", "/usr/man"] {
        let p = PathBuf::from(c);
        if p.is_dir() {
            roots.push(p);
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = ".TH TEST 1\n.SH NAME\ntest \\- a test command\n.SH SYNOPSIS\n.B test\n[OPTIONS]\n.do stuff\n";

    #[test]
    fn parse_th_and_name_aaa() {
        let d = std::env::temp_dir().join(format!("sman{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let p = d.join("test.1");
        fs::write(&p, PAGE).unwrap();
        let pg = parse_page(&p).unwrap();
        assert_eq!(pg.name, "test");
        assert_eq!(pg.description, "a test command");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn index_and_lookup_aaa() {
        let d = std::env::temp_dir().join(format!("sman2{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("man1")).unwrap();
        fs::write(d.join("man1/test.1"), PAGE).unwrap();
        let idx = build_index(std::slice::from_ref(&d)).unwrap();
        assert_eq!(idx.len(), 1);
        let p = lookup(&idx, "test", None).unwrap();
        assert_eq!(p.section, "1");
        let hits = search(&idx, "test command");
        assert_eq!(hits.len(), 1);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn render_strips_roff_aaa() {
        let d = std::env::temp_dir().join(format!("sman3{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let p = d.join("x.1");
        fs::write(
            &p,
            ".TH X 1\n.SH NAME\nx \\- x cmd\n.SH OPTIONS\n.TP\n.B \\-v\nverbose mode\n",
        )
        .unwrap();
        let out = render(&p).unwrap();
        assert!(out.contains("NAME"));
        assert!(out.contains("x - x cmd"));
        assert!(out.contains("verbose mode"));
        assert!(!out.contains(".SH"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn section_from_man_dir_and_lookup_respects_section_aaa() {
        // Arrange — page without .TH section inside a man3 dir
        let d = std::env::temp_dir().join(format!("sman4{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("man3")).unwrap();
        let p = d.join("man3/printf.3");
        fs::write(&p, ".TH PRINTF 3\n.SH NAME\nprintf \\- format output\n").unwrap();
        let pg = parse_page(&p).unwrap();
        // Act & Assert — section comes from .TH here; also test fallback
        assert_eq!(pg.section, "3");
        let p2 = d.join("man3/other.3");
        fs::write(&p2, ".SH NAME\nother \\- other cmd\n").unwrap();
        let pg2 = parse_page(&p2).unwrap();
        assert_eq!(pg2.section, "3"); // man3 -> "3", not "man3"
                                      // lookup with explicit section must not cross sections
        let mut idx = BTreeMap::new();
        idx.insert("printf(3)".to_string(), pg);
        assert!(lookup(&idx, "printf", Some("1")).is_none());
        assert!(lookup(&idx, "printf", Some("3")).is_some());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn unescape_aaa() {
        assert_eq!(unescape("a\\-b"), "a-b");
        assert_eq!(unescape("a\\&b"), "ab");
        assert_eq!(unescape("\\\\"), "\\");
    }
}
