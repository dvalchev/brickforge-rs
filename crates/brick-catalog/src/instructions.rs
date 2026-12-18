use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};

/// One official PDF building instruction booklet discovered for a set.
#[derive(Debug, Clone)]
pub struct InstructionBooklet {
    pub index: usize,
    pub title: String,
    pub pdf_url: String,
    pub filename: String,
}

/// Extracts the base numeric set ID from a Rebrickable set number (e.g. `"21065-1"` -> `"21065"`).
pub fn base_set_number(set_num: &str) -> String {
    let trimmed = set_num.trim();
    if let Some((base, suffix)) = trimmed.rsplit_once('-') {
        if !base.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
            return base.to_string();
        }
    }
    trimmed.to_string()
}

/// Official LEGO Building Instructions web page for a set.
pub fn lego_instructions_url(set_num: &str) -> String {
    let base = base_set_number(set_num);
    format!("https://www.lego.com/en-us/service/buildinginstructions/{base}")
}

/// Rebrickable set overview & instructions page for a set.
pub fn rebrickable_set_url(set_num: &str) -> String {
    let clean = set_num.trim();
    format!("https://rebrickable.com/sets/{clean}/")
}

/// Fetches the official LEGO building instructions page for `set_num` and extracts
/// direct PDF booklet download URLs (e.g. `https://assets.prod.dbix.i.lego.com/pdf/...`).
pub fn fetch_lego_instruction_pdfs(set_num: &str) -> Result<Vec<InstructionBooklet>> {
    let url = lego_instructions_url(set_num);
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) BrickForge-RS/0.1")
        .build()?;

    let html = client
        .get(&url)
        .send()
        .with_context(|| format!("Failed to reach {url}"))?
        .error_for_status()
        .with_context(|| format!("LEGO instructions page returned error for {set_num}"))?
        .text()?;

    Ok(extract_instruction_pdfs_from_html(&html, set_num))
}

/// Parses direct LEGO instruction PDF links from HTML text.
pub fn extract_instruction_pdfs_from_html(html: &str, set_num: &str) -> Vec<InstructionBooklet> {
    let mut urls: Vec<String> = Vec::new();
    let lower = html.to_ascii_lowercase();

    for (pos, _) in lower.match_indices(".pdf") {
        let end = pos + 4;
        // Walk backwards to find `https://`
        let search_start = pos.saturating_sub(256);
        let slice = &html[search_start..end];
        if let Some(rel_https) = slice.rfind("https://") {
            let candidate = &slice[rel_https..];
            // Reject URLs containing quotes, whitespace, or angle brackets
            if candidate
                .bytes()
                .any(|b| matches!(b, b'"' | b'\'' | b'<' | b'>' | b' ' | b'\n' | b'\r' | b'\t'))
            {
                continue;
            }
            let cand_lower = candidate.to_ascii_lowercase();
            let is_instruction_pdf = (cand_lower.contains("/pdf/")
                || cand_lower.contains("buildinginstructions"))
                && !cand_lower.contains("sustainability")
                && !cand_lower.contains("slavery")
                && !cand_lower.contains("privacy");
            if is_instruction_pdf && !urls.iter().any(|u| u == candidate) {
                urls.push(candidate.to_string());
            }
        }
    }

    let base = base_set_number(set_num);
    urls.into_iter()
        .enumerate()
        .map(|(i, pdf_url)| {
            let tail = pdf_url
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("manual.pdf");
            let filename = format!("{base}_booklet{}_{tail}", i + 1);
            InstructionBooklet {
                index: i + 1,
                title: format!("Booklet {} ({tail})", i + 1),
                pdf_url,
                filename,
            }
        })
        .collect()
}

/// Downloads an instruction PDF into `dest_dir/filename` (reusing an existing cached copy)
/// and returns the local file path.
pub fn download_instruction_pdf(
    pdf_url: &str,
    dest_dir: &Path,
    filename: &str,
) -> Result<PathBuf> {
    fs::create_dir_all(dest_dir)?;
    let target = dest_dir.join(filename);
    if target.is_file() && fs::metadata(&target).map(|m| m.len() > 1024).unwrap_or(false) {
        return Ok(target);
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) BrickForge-RS/0.1")
        .build()?;

    let bytes = client
        .get(pdf_url)
        .send()
        .with_context(|| format!("Failed to download {pdf_url}"))?
        .error_for_status()?
        .bytes()?;

    fs::write(&target, &bytes)
        .with_context(|| format!("Failed to save PDF to {}", target.display()))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_instruction_urls_and_extracts_pdfs() {
        assert_eq!(base_set_number("21065-1"), "21065");
        assert_eq!(base_set_number("10305"), "10305");
        assert_eq!(
            lego_instructions_url("21065-1"),
            "https://www.lego.com/en-us/service/buildinginstructions/21065"
        );
        assert_eq!(
            rebrickable_set_url("21065-1"),
            "https://rebrickable.com/sets/21065-1/"
        );

        let sample_html = r#"
            <a href="https://assets.prod.dbix.i.lego.com/pdf/21065/6655036.pdf">B1</a>
            <a href="https://assets.prod.dbix.i.lego.com/pdf/21065/6655037.pdf">B2</a>
            <a href="https://www.lego.com/cdn/cs/sustainability/assets/LEGO_Modern_Slavery_Statement.pdf">Policy</a>
        "#;
        let booklets = extract_instruction_pdfs_from_html(sample_html, "21065-1");
        assert_eq!(booklets.len(), 2);
        assert_eq!(
            booklets[0].pdf_url,
            "https://assets.prod.dbix.i.lego.com/pdf/21065/6655036.pdf"
        );
        assert_eq!(booklets[1].index, 2);
    }
}
