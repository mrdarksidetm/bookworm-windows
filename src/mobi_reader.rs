// Pure Rust MOBI / PRC reader using the `mobi` crate.
// Extracts metadata and converts book HTML into unified TextBlock items.

use std::path::Path;

use mobi::Mobi;

use crate::text_extract::{extract_blocks_from_xhtml, TextBlock};

pub struct MobiBookData {
    pub title: Option<String>,
    pub author: Option<String>,
    pub blocks: Vec<TextBlock>,
}

pub fn read_metadata_only(path: &Path) -> Result<(Option<String>, Option<String>), String> {
    let m = Mobi::from_path(path).map_err(|e| format!("Invalid MOBI/PRC: {e:?}"))?;
    let title = Some(m.title()).filter(|s| !s.trim().is_empty());
    let author = m.author().filter(|s| !s.trim().is_empty());
    Ok((title, author))
}

pub fn open_mobi(path: &Path) -> Result<MobiBookData, String> {
    let m = Mobi::from_path(path).map_err(|e| format!("Failed to open MOBI/PRC: {e:?}"))?;
    let title = Some(m.title()).filter(|s| !s.trim().is_empty());
    let author = m.author().filter(|s| !s.trim().is_empty());
    let html = m
        .content_as_string_lossy();
    let blocks = extract_blocks_from_xhtml(&html);
    if blocks.is_empty() {
        return Err("MOBI file appears empty or DRM-protected".to_string());
    }
    Ok(MobiBookData {
        title,
        author,
        blocks,
    })
}
