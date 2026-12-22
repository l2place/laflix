//! Subtitle parsing and conversion for SRT, WebVTT, ASS and SSA.
//!
//! [`parse`] sniffs or accepts an explicit format and returns cues sorted by start
//! time with sequential 1-based `index` values. Inverted cue ranges (`end < start`)
//! are clamped to a zero-length cue at `start`. Empty cues are dropped. Input larger
//! than 8 MiB is rejected with [`SubtitleError::TooLarge`].
//!
//! [`convert_to_vtt`] is the one-call path used by the API layer to turn downloaded
//! SRT/ASS/SSA files into WebVTT for the subtitle preview endpoint.

use serde::{Deserialize, Serialize};

/// Hard cap on accepted subtitle input: 8 MiB.
const MAX_SUBTITLE_BYTES: usize = 8 * 1024 * 1024;

/// Supported subtitle container formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleFormat {
    Srt,
    Vtt,
    Ass,
    Ssa,
}

/// One subtitle cue. `index` is assigned by the parser as 1..=n in output order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Errors produced while parsing or converting subtitles.
#[derive(Debug, thiserror::Error)]
pub enum SubtitleError {
    #[error("subtitle parse error: {0}")]
    Parse(String),
    #[error("unsupported subtitle format: {0}")]
    UnsupportedFormat(String),
    #[error("invalid subtitle timestamp: {0}")]
    InvalidTimestamp(String),
    #[error("subtitle content too large: {0}")]
    TooLarge(String),
}

// ---------------------------------------------------------------------------
// Format detection
// ---------------------------------------------------------------------------

/// Detects the format from a filename extension (`.srt`, `.vtt`, `.ass`, `.ssa`),
/// falling back to content sniffing when the extension is missing or unknown:
/// a `WEBVTT` header means VTT, `[Script Info]`/`[Events]` means ASS, and a `-->`
/// timing line with comma timestamps means SRT. Anything else defaults to SRT.
pub fn detect_format(filename: Option<&str>, content: &str) -> SubtitleFormat {
    if let Some(name) = filename {
        let lowered = name.trim().to_ascii_lowercase();
        if let Some((_, extension)) = lowered.rsplit_once('.') {
            match extension.trim() {
                "srt" => return SubtitleFormat::Srt,
                "vtt" => return SubtitleFormat::Vtt,
                "ass" => return SubtitleFormat::Ass,
                "ssa" => return SubtitleFormat::Ssa,
                _ => {}
            }
        }
    }
    sniff_format(content)
}

fn sniff_format(content: &str) -> SubtitleFormat {
    let trimmed = content.trim_start_matches('\u{feff}').trim_start();
    let first_line = trimmed.split('\n').next().unwrap_or("").trim();
    if starts_with_keyword(first_line, "WEBVTT") {
        return SubtitleFormat::Vtt;
    }
    let lowered = trimmed.to_ascii_lowercase();
    if lowered.contains("[script info]") || lowered.contains("[events]") {
        return SubtitleFormat::Ass;
    }
    if trimmed.contains("-->") {
        if has_srt_comma_timestamps(trimmed) {
            return SubtitleFormat::Srt;
        }
        return SubtitleFormat::Vtt;
    }
    SubtitleFormat::Srt
}

fn has_srt_comma_timestamps(content: &str) -> bool {
    content.lines().any(|line| match line.split_once("-->") {
        Some((left, right)) => {
            let end_token = right.split_whitespace().next().unwrap_or("");
            left.contains(',') && end_token.contains(',')
        }
        None => false,
    })
}

fn starts_with_keyword(text: &str, keyword: &str) -> bool {
    match text.strip_prefix(keyword) {
        Some(rest) => rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t'),
        None => false,
    }
}

// ---------------------------------------------------------------------------
// Parsing entry points
// ---------------------------------------------------------------------------

/// Parses subtitle content in any supported format.
///
/// When `format` is `None` it is detected via [`detect_format`] (content sniffing).
/// Returns cues sorted by `start_ms` with indices reassigned `1..=n`.
pub fn parse(content: &str, format: Option<SubtitleFormat>) -> Result<Vec<Cue>, SubtitleError> {
    if content.len() > MAX_SUBTITLE_BYTES {
        return Err(SubtitleError::TooLarge(format!(
            "subtitle content is {} bytes, limit is {} bytes",
            content.len(),
            MAX_SUBTITLE_BYTES
        )));
    }
    let format = format.unwrap_or_else(|| detect_format(None, content));
    match format {
        SubtitleFormat::Srt => parse_srt(content),
        SubtitleFormat::Vtt => parse_vtt(content),
        SubtitleFormat::Ass | SubtitleFormat::Ssa => parse_ass(content),
    }
}

/// Formats cues as WebVTT: `WEBVTT\n\n` header, `HH:MM:SS.mmm` timestamps, a blank
/// line between cues. Cues with empty text are omitted. Any literal `-->` inside cue
/// text is emitted as `--&gt;` so the payload stays valid WebVTT.
pub fn to_vtt(cues: &[Cue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    let mut first = true;
    for cue in cues {
        let text = clean_cue_text(&cue.text, true);
        if text.is_empty() {
            continue;
        }
        if !first {
            out.push('\n');
        }
        first = false;
        out.push_str(&format_timestamp(cue.start_ms, '.'));
        out.push_str(" --> ");
        out.push_str(&format_timestamp(cue.end_ms, '.'));
        out.push('\n');
        out.push_str(&text);
        out.push('\n');
    }
    out
}

/// Formats cues as SubRip (SRT) with 1-based sequential numbering and
/// `HH:MM:SS,mmm` timestamps. Cues with empty text are omitted.
pub fn to_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    let mut number = 0usize;
    for cue in cues {
        let text = clean_cue_text(&cue.text, false);
        if text.is_empty() {
            continue;
        }
        number += 1;
        if number > 1 {
            out.push('\n');
        }
        out.push_str(&number.to_string());
        out.push('\n');
        out.push_str(&format_timestamp(cue.start_ms, ','));
        out.push_str(" --> ");
        out.push_str(&format_timestamp(cue.end_ms, ','));
        out.push('\n');
        out.push_str(&text);
        out.push('\n');
    }
    out
}

/// Parses any supported input and renders it as WebVTT.
pub fn convert_to_vtt(
    content: &str,
    format: Option<SubtitleFormat>,
) -> Result<String, SubtitleError> {
    let cues = parse(content, format)?;
    Ok(to_vtt(&cues))
}

/// Plain-text transcript: cue texts trimmed and joined with a blank line.
pub fn plain_text(cues: &[Cue]) -> String {
    let mut out = String::new();
    let mut first = true;
    for cue in cues {
        let text = cue.text.trim();
        if text.is_empty() {
            continue;
        }
        if !first {
            out.push_str("\n\n");
        }
        first = false;
        out.push_str(text);
    }
    out
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Strips a leading UTF-8 BOM and normalizes CRLF / lone CR line endings to LF.
fn normalize_content(content: &str) -> String {
    let stripped = content.trim_start_matches('\u{feff}');
    if stripped.contains('\r') {
        stripped.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        stripped.to_string()
    }
}

fn sort_and_renumber(mut cues: Vec<Cue>) -> Vec<Cue> {
    cues.sort_by_key(|cue| cue.start_ms);
    for (position, cue) in cues.iter_mut().enumerate() {
        cue.index = position + 1;
    }
    cues
}

fn invalid_timestamp(kind: &str, raw: &str) -> SubtitleError {
    SubtitleError::InvalidTimestamp(format!("invalid {kind} timestamp: {raw:?}"))
}

fn parse_uint(text: &str, min_digits: usize, max_digits: usize) -> Option<u64> {
    if text.len() < min_digits
        || text.len() > max_digits
        || !text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    text.parse::<u64>().ok()
}

fn parse_fixed_uint(text: &str, digits: usize) -> Option<u64> {
    if text.len() != digits || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u64>().ok()
}

fn assemble_ms(hours: u64, minutes: u64, seconds: u64, millis: u64) -> Option<u64> {
    if minutes >= 60 || seconds >= 60 {
        return None;
    }
    hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?
        .checked_add(millis)
}

/// Splits `<start> --> <end>[ trailing stuff]` and parses both timestamps with
/// `parse_timestamp`. Anything after the end timestamp (SRT coordinates or WebVTT
/// settings) is ignored. Inverted ranges are clamped so `end == start`.
fn parse_timing_line(
    line: &str,
    parse_timestamp: fn(&str) -> Result<u64, SubtitleError>,
) -> Result<(u64, u64), SubtitleError> {
    let Some((left, right)) = line.split_once("-->") else {
        return Err(SubtitleError::Parse(format!(
            "timing line is missing '-->': {}",
            line.trim()
        )));
    };
    let start_ms = parse_timestamp(left.trim())?;
    let end_token = right.split_whitespace().next().unwrap_or("");
    if end_token.is_empty() {
        return Err(SubtitleError::InvalidTimestamp(format!(
            "missing end timestamp in line: {}",
            line.trim()
        )));
    }
    let end_ms = parse_timestamp(end_token)?;
    Ok((start_ms, end_ms.max(start_ms)))
}

fn format_timestamp(ms: u64, fraction_separator: char) -> String {
    let hours = ms / 3_600_000;
    let minutes = (ms / 60_000) % 60;
    let seconds = (ms / 1_000) % 60;
    let millis = ms % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}{fraction_separator}{millis:03}")
}

/// Normalizes cue text for output: LF newlines, blank lines removed (a blank line
/// would terminate a WebVTT/SRT cue block), trailing whitespace trimmed per line.
/// Optionally escapes `-->` so WebVTT payload lines stay spec-valid.
fn clean_cue_text(text: &str, escape_arrow: bool) -> String {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    for raw_line in normalized.split('\n') {
        let line = raw_line.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        if escape_arrow && line.contains("-->") {
            lines.push(line.replace("-->", "--&gt;"));
        } else {
            lines.push(line.to_string());
        }
    }
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// SRT
// ---------------------------------------------------------------------------

fn parse_srt_timestamp(raw: &str) -> Result<u64, SubtitleError> {
    let token = raw.trim();
    let mut parts = token.split(':');
    let (Some(hours_text), Some(minutes_text), Some(seconds_fraction), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid_timestamp("SRT", token));
    };
    let hours = parse_uint(hours_text, 1, 4).ok_or_else(|| invalid_timestamp("SRT", token))?;
    let minutes = parse_uint(minutes_text, 1, 2).ok_or_else(|| invalid_timestamp("SRT", token))?;
    let (seconds_text, fraction_text) = seconds_fraction
        .split_once(|c| c == ',' || c == '.')
        .ok_or_else(|| invalid_timestamp("SRT", token))?;
    let seconds = parse_uint(seconds_text, 1, 2).ok_or_else(|| invalid_timestamp("SRT", token))?;
    let millis = parse_fixed_uint(fraction_text, 3).ok_or_else(|| invalid_timestamp("SRT", token))?;
    assemble_ms(hours, minutes, seconds, millis).ok_or_else(|| invalid_timestamp("SRT", token))
}

fn parse_srt(content: &str) -> Result<Vec<Cue>, SubtitleError> {
    let normalized = normalize_content(content);
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut cues = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        if !line.contains("-->") {
            i += 1;
            continue;
        }
        let (start_ms, end_ms) = parse_timing_line(line, parse_srt_timestamp)?;
        i += 1;

        let mut text_lines: Vec<&str> = Vec::new();
        while i < lines.len() {
            let text_line = lines[i];
            if text_line.trim().is_empty() {
                break;
            }
            if is_cue_number_before_timing(&lines, i) {
                break;
            }
            // A valid timing line ends this cue; an arrow inside ordinary text stays text.
            if text_line.contains("-->") && parse_timing_line(text_line, parse_srt_timestamp).is_ok() {
                break;
            }
            text_lines.push(text_line);
            i += 1;
        }

        let text = text_lines.join("\n").trim().to_string();
        if !text.is_empty() {
            cues.push(Cue {
                index: 0,
                start_ms,
                end_ms,
                text,
            });
        }
    }

    Ok(sort_and_renumber(cues))
}

/// True when `lines[idx]` is a bare cue number immediately followed by a timing line
/// (a new cue that was not separated from the previous one by a blank line).
fn is_cue_number_before_timing(lines: &[&str], idx: usize) -> bool {
    let line = lines[idx].trim();
    if line.is_empty() || !line.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    lines
        .get(idx + 1)
        .map(|next| next.contains("-->"))
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// WebVTT
// ---------------------------------------------------------------------------

fn parse_vtt_timestamp(raw: &str) -> Result<u64, SubtitleError> {
    let token = raw.trim();
    let parts: Vec<&str> = token.split(':').collect();
    let (hours, minutes, seconds_fraction) = match parts.as_slice() {
        [hours_text, minutes_text, seconds_fraction] => (
            parse_uint(hours_text, 1, 4).ok_or_else(|| invalid_timestamp("WebVTT", token))?,
            parse_uint(minutes_text, 1, 2).ok_or_else(|| invalid_timestamp("WebVTT", token))?,
            *seconds_fraction,
        ),
        [minutes_text, seconds_fraction] => (
            0,
            parse_uint(minutes_text, 1, 2).ok_or_else(|| invalid_timestamp("WebVTT", token))?,
            *seconds_fraction,
        ),
        _ => return Err(invalid_timestamp("WebVTT", token)),
    };
    let (seconds_text, fraction_text) = seconds_fraction
        .split_once('.')
        .ok_or_else(|| invalid_timestamp("WebVTT", token))?;
    let seconds = parse_uint(seconds_text, 1, 2).ok_or_else(|| invalid_timestamp("WebVTT", token))?;
    let millis = parse_fixed_uint(fraction_text, 3).ok_or_else(|| invalid_timestamp("WebVTT", token))?;
    assemble_ms(hours, minutes, seconds, millis).ok_or_else(|| invalid_timestamp("WebVTT", token))
}

fn is_vtt_non_cue_block(first_line: &str) -> bool {
    starts_with_keyword(first_line, "NOTE")
        || starts_with_keyword(first_line, "STYLE")
        || starts_with_keyword(first_line, "REGION")
}

fn parse_vtt(content: &str) -> Result<Vec<Cue>, SubtitleError> {
    let normalized = normalize_content(content);
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut idx = 0;

    // Skip leading blank lines and the WEBVTT header block (title + header metadata).
    while idx < lines.len() && lines[idx].trim().is_empty() {
        idx += 1;
    }
    if idx < lines.len() && starts_with_keyword(lines[idx].trim(), "WEBVTT") {
        idx += 1;
        while idx < lines.len() && !lines[idx].trim().is_empty() && !lines[idx].contains("-->") {
            idx += 1;
        }
    }

    let mut cues = Vec::new();
    while idx < lines.len() {
        while idx < lines.len() && lines[idx].trim().is_empty() {
            idx += 1;
        }
        if idx >= lines.len() {
            break;
        }
        let block_start = idx;
        while idx < lines.len() && !lines[idx].trim().is_empty() {
            idx += 1;
        }
        let block = &lines[block_start..idx];
        let Some(first) = block.first() else {
            continue;
        };
        let first_trimmed = first.trim();
        if is_vtt_non_cue_block(first_trimmed) {
            continue;
        }
        let timing_offset = if first_trimmed.contains("-->") {
            0
        } else if block.len() >= 2 && block[1].contains("-->") {
            1
        } else {
            // Stray block without a timing line (not NOTE/STYLE/REGION): ignore.
            continue;
        };
        let (start_ms, end_ms) = parse_timing_line(block[timing_offset], parse_vtt_timestamp)?;
        let text = block[timing_offset + 1..].join("\n").trim().to_string();
        if !text.is_empty() {
            cues.push(Cue {
                index: 0,
                start_ms,
                end_ms,
                text,
            });
        }
    }

    Ok(sort_and_renumber(cues))
}

// ---------------------------------------------------------------------------
// ASS / SSA
// ---------------------------------------------------------------------------

fn parse_ass_timestamp(raw: &str) -> Result<u64, SubtitleError> {
    let token = raw.trim();
    let mut parts = token.split(':');
    let (Some(hours_text), Some(minutes_text), Some(seconds_centis), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid_timestamp("ASS", token));
    };
    let hours = parse_uint(hours_text, 1, 4).ok_or_else(|| invalid_timestamp("ASS", token))?;
    let minutes = parse_uint(minutes_text, 1, 2).ok_or_else(|| invalid_timestamp("ASS", token))?;
    let (seconds_text, centis_text) = seconds_centis
        .split_once('.')
        .ok_or_else(|| invalid_timestamp("ASS", token))?;
    let seconds = parse_uint(seconds_text, 1, 2).ok_or_else(|| invalid_timestamp("ASS", token))?;
    let centis = parse_fixed_uint(centis_text, 2).ok_or_else(|| invalid_timestamp("ASS", token))?;
    let millis = centis
        .checked_mul(10)
        .ok_or_else(|| invalid_timestamp("ASS", token))?;
    assemble_ms(hours, minutes, seconds, millis).ok_or_else(|| invalid_timestamp("ASS", token))
}

struct AssColumns {
    count: usize,
    start: usize,
    end: usize,
    text: usize,
}

fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    if text.len() < prefix.len() {
        return None;
    }
    if text.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes()) {
        Some(&text[prefix.len()..])
    } else {
        None
    }
}

/// Splits a Dialogue payload into `count` comma-separated fields where the field at
/// `text_index` is allowed to contain commas. Fields before Text are taken from the
/// left, fields after Text from the right, so reordered Format columns still work.
fn split_ass_fields(input: &str, count: usize, text_index: usize) -> Option<Vec<&str>> {
    if count == 0 || text_index >= count {
        return None;
    }
    let mut fields: Vec<&str> = Vec::with_capacity(count);
    let mut rest = input;
    for _ in 0..text_index {
        let (field, remainder) = rest.split_once(',')?;
        fields.push(field);
        rest = remainder;
    }
    let trailing = count - text_index - 1;
    if trailing == 0 {
        fields.push(rest);
        return Some(fields);
    }
    let mut tail: Vec<&str> = Vec::with_capacity(trailing);
    let mut text_and_tail = rest;
    for _ in 0..trailing {
        let (head, tail_field) = text_and_tail.rsplit_once(',')?;
        tail.push(tail_field);
        text_and_tail = head;
    }
    fields.push(text_and_tail);
    fields.extend(tail.into_iter().rev());
    Some(fields)
}

/// Removes ASS override blocks (`{...}`). An unmatched `{` without a closing `}` is
/// kept as literal text.
fn strip_ass_override_blocks(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            if let Some(offset) = chars[i + 1..].iter().position(|&c| c == '}') {
                i += offset + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn process_ass_text(raw: &str) -> String {
    let stripped = strip_ass_override_blocks(raw);
    let mut out = String::with_capacity(stripped.len());
    let mut chars = stripped.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek().copied() {
                Some('N') | Some('n') => {
                    chars.next();
                    out.push('\n');
                }
                Some('h') => {
                    chars.next();
                    out.push(' ');
                }
                _ => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn parse_ass(content: &str) -> Result<Vec<Cue>, SubtitleError> {
    let normalized = normalize_content(content);
    let mut cues = Vec::new();
    let mut in_events = false;
    let mut columns: Option<AssColumns> = None;

    for raw_line in normalized.split('\n') {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
            let section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            in_events = section == "events";
            columns = None;
            continue;
        }
        if !in_events {
            continue;
        }
        if let Some(rest) = strip_prefix_ci(line, "format:") {
            let names: Vec<String> = rest
                .split(',')
                .map(|name| name.trim().to_ascii_lowercase())
                .collect();
            let find = |wanted: &str| names.iter().position(|name| name == wanted);
            let (Some(start), Some(end), Some(text)) = (find("start"), find("end"), find("text"))
            else {
                return Err(SubtitleError::Parse(format!(
                    "ASS Format line is missing a Start, End or Text column: {line}"
                )));
            };
            columns = Some(AssColumns {
                count: names.len(),
                start,
                end,
                text,
            });
            continue;
        }
        if let Some(rest) = strip_prefix_ci(line, "dialogue:") {
            let Some(cols) = columns.as_ref() else {
                return Err(SubtitleError::Parse(
                    "ASS Dialogue line appears before any Format line".to_string(),
                ));
            };
            let payload = rest.trim_start();
            let fields = split_ass_fields(payload, cols.count, cols.text).ok_or_else(|| {
                SubtitleError::Parse(format!(
                    "ASS Dialogue line does not match the Format columns: {line}"
                ))
            })?;
            let start_ms = parse_ass_timestamp(fields[cols.start].trim())?;
            let end_ms = parse_ass_timestamp(fields[cols.end].trim())?;
            let text = process_ass_text(fields[cols.text]);
            if !text.is_empty() {
                cues.push(Cue {
                    index: 0,
                    start_ms,
                    end_ms: end_ms.max(start_ms),
                    text,
                });
            }
        }
    }

    Ok(sort_and_renumber(cues))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(index: usize, start_ms: u64, end_ms: u64, text: &str) -> Cue {
        Cue {
            index,
            start_ms,
            end_ms,
            text: text.to_string(),
        }
    }

    // ----- detection -------------------------------------------------------

    #[test]
    fn detect_format_prefers_known_extensions() {
        assert_eq!(detect_format(Some("movie.srt"), ""), SubtitleFormat::Srt);
        assert_eq!(detect_format(Some("movie.VTT"), "not a subtitle"), SubtitleFormat::Vtt);
        assert_eq!(detect_format(Some("movie.ass"), ""), SubtitleFormat::Ass);
        assert_eq!(detect_format(Some("movie.ssa"), ""), SubtitleFormat::Ssa);
        assert_eq!(detect_format(Some("C:\\subs\\movie.SRT"), ""), SubtitleFormat::Srt);
        // Extension wins even when the content looks like another format.
        assert_eq!(
            detect_format(Some("movie.vtt"), "1\n00:00:01,000 --> 00:00:02,000\nhi\n"),
            SubtitleFormat::Vtt
        );
    }

    #[test]
    fn detect_format_sniffs_content_when_extension_is_missing_or_unknown() {
        let vtt = "\u{feff}WEBVTT\n\n00:01.000 --> 00:02.000\nhi\n";
        assert_eq!(detect_format(None, vtt), SubtitleFormat::Vtt);
        assert_eq!(detect_format(Some("movie.txt"), vtt), SubtitleFormat::Vtt);
        assert_eq!(detect_format(Some("movie"), vtt), SubtitleFormat::Vtt);

        let ass = "[Script Info]\nTitle: x\n[Events]\n";
        assert_eq!(detect_format(None, ass), SubtitleFormat::Ass);
        assert_eq!(detect_format(Some("movie.bin"), "[Events]\nFormat: ...\n"), SubtitleFormat::Ass);

        let ssa = "[Script Info]\nScriptType: v4.00\n\n[Events]\nFormat: Marked, Start, End, Text\n";
        assert_eq!(detect_format(None, ssa), SubtitleFormat::Ass);

        let srt = "1\r\n00:00:01,000 --> 00:00:02,000\r\nHello\r\n";
        assert_eq!(detect_format(None, srt), SubtitleFormat::Srt);
        assert_eq!(detect_format(Some("movie.xyz"), srt), SubtitleFormat::Srt);

        // Arrow timestamps with dots but no WEBVTT header are treated as VTT.
        let headerless_vtt = "00:00:01.000 --> 00:00:02.000\nHello\n";
        assert_eq!(detect_format(None, headerless_vtt), SubtitleFormat::Vtt);
    }

    // ----- SRT -------------------------------------------------------------

    #[test]
    fn parse_srt_handles_bom_crlf_coordinates_and_multiline_text() {
        let content = "\u{feff}1\r\n\
            00:00:01,000 --> 00:00:03,500 X1:100 X2:200 Y1:10 Y2:20\r\n\
            First line\r\n\
            Second line\r\n\
            \r\n\
            2\r\n\
            00:00:04,250 --> 00:00:06,000\r\n\
            Next cue\r\n";
        let cues = parse(content, None).expect("parse srt");
        assert_eq!(
            cues,
            vec![
                cue(1, 1_000, 3_500, "First line\nSecond line"),
                cue(2, 4_250, 6_000, "Next cue"),
            ]
        );
    }

    #[test]
    fn parse_srt_sorts_out_of_order_cues_and_renumbers() {
        let content = "1\n\
            00:00:10,000 --> 00:00:12,000\n\
            Later\n\n\
            2\n\
            00:00:05,000 --> 00:00:06,000\n\
            Earlier\n\n\
            3\n\
            00:00:07,000 --> 00:00:08,000\n\
            Middle\n";
        let cues = parse(content, Some(SubtitleFormat::Srt)).expect("parse srt");
        assert_eq!(
            cues,
            vec![
                cue(1, 5_000, 6_000, "Earlier"),
                cue(2, 7_000, 8_000, "Middle"),
                cue(3, 10_000, 12_000, "Later"),
            ]
        );
        assert_eq!(cues.iter().map(|c| c.index).collect::<Vec<_>>(), vec![1, 2, 3]);
    }

    #[test]
    fn parse_srt_accepts_dot_timestamps_and_optional_index_lines() {
        let content = "00:00:01.250 --> 00:00:02.500\n\
            Alpha\n\n\
            00:00:03.000 --> 00:00:04.000\n\
            Beta\n";
        let cues = parse(content, Some(SubtitleFormat::Srt)).expect("parse srt");
        assert_eq!(
            cues,
            vec![cue(1, 1_250, 2_500, "Alpha"), cue(2, 3_000, 4_000, "Beta")]
        );
    }

    #[test]
    fn parse_srt_handles_missing_blank_lines_and_numeric_text() {
        // No blank line between cues: the bare "2" before the next timing line is an index.
        let no_blank = "1\n\
            00:00:01,000 --> 00:00:02,000\n\
            First\n\
            2\n\
            00:00:03,000 --> 00:00:04,000\n\
            Second\n";
        let cues = parse(no_blank, Some(SubtitleFormat::Srt)).expect("parse srt");
        assert_eq!(
            cues,
            vec![cue(1, 1_000, 2_000, "First"), cue(2, 3_000, 4_000, "Second")]
        );

        // A numeric last text line followed by a blank line stays in the cue.
        let numeric_text = "1\n\
            00:00:01,000 --> 00:00:02,000\n\
            Count:\n\
            42\n\n\
            2\n\
            00:00:03,000 --> 00:00:04,000\n\
            Next\n";
        let cues = parse(numeric_text, Some(SubtitleFormat::Srt)).expect("parse srt");
        assert_eq!(
            cues,
            vec![
                cue(1, 1_000, 2_000, "Count:\n42"),
                cue(2, 3_000, 4_000, "Next"),
            ]
        );
    }

    #[test]
    fn parse_srt_keeps_arrow_inside_text_lines() {
        let content = "1\n\
            00:00:01,000 --> 00:00:02,000\n\
            A --> B\n\
            still the same cue\n";
        let cues = parse(content, Some(SubtitleFormat::Srt)).expect("parse srt");
        assert_eq!(cues, vec![cue(1, 1_000, 2_000, "A --> B\nstill the same cue")]);
    }

    #[test]
    fn parse_srt_clamps_inverted_ranges() {
        let content = "00:00:05,000 --> 00:00:02,000\nBackwards\n";
        let cues = parse(content, Some(SubtitleFormat::Srt)).expect("parse srt");
        assert_eq!(cues, vec![cue(1, 5_000, 5_000, "Backwards")]);
    }

    #[test]
    fn parse_srt_drops_empty_cues() {
        let content = "1\n\
            00:00:01,000 --> 00:00:02,000\n\n\
            2\n\
            00:00:03,000 --> 00:00:04,000\n   \n\n\
            3\n\
            00:00:05,000 --> 00:00:06,000\nReal\n";
        let cues = parse(content, Some(SubtitleFormat::Srt)).expect("parse srt");
        assert_eq!(cues, vec![cue(1, 5_000, 6_000, "Real")]);
    }

    #[test]
    fn parse_srt_reports_invalid_timestamps() {
        for bad in [
            "1\n00:00:61,000 --> 00:00:02,000\nBad seconds\n",
            "1\n00:00:01,000 --> 00:00:02,00\nShort millis\n",
            "1\n00:00:01 --> 00:00:02,000\nMissing fraction\n",
            "1\ntotally bogus --> nope\nGarbage\n",
        ] {
            let err = parse(bad, Some(SubtitleFormat::Srt)).expect_err(bad);
            match err {
                SubtitleError::InvalidTimestamp(_) | SubtitleError::Parse(_) => {}
                other => panic!("unexpected error for {bad:?}: {other}"),
            }
        }
    }

    // ----- WebVTT ----------------------------------------------------------

    #[test]
    fn parse_vtt_skips_header_notes_styles_regions_and_settings() {
        let content = "WEBVTT - Sample\r\n\
            Kind: captions\r\n\
            Language: en\r\n\
            \r\n\
            NOTE\r\n\
            This is a comment\r\n\
            spanning lines\r\n\
            \r\n\
            STYLE\r\n\
            ::cue {\r\n\
              color: lime;\r\n\
            }\r\n\
            \r\n\
            REGION\r\n\
            id:fred\r\n\
            width:40%\r\n\
            \r\n\
            intro\r\n\
            00:00:01.000 --> 00:00:04.000 align:start position:10%\r\n\
            Hello <v Bob>world</v>\r\n\
            Second line\r\n\
            \r\n\
            01:05.500 --> 01:07.000 line:0\r\n\
            Short form\r\n";
        let cues = parse(content, None).expect("parse vtt");
        assert_eq!(
            cues,
            vec![
                cue(1, 1_000, 4_000, "Hello <v Bob>world</v>\nSecond line"),
                cue(2, 65_500, 67_000, "Short form"),
            ]
        );
    }

    #[test]
    fn parse_vtt_handles_bom_crlf_and_full_and_short_timestamps() {
        let content = "\u{feff}WEBVTT\r\n\
            \r\n\
            01:02:03.004 --> 01:02:05.000\r\n\
            Long form\r\n\
            \r\n\
            00:10.250 --> 00:12.500\r\n\
            Short form\r\n";
        let cues = parse(content, Some(SubtitleFormat::Vtt)).expect("parse vtt");
        assert_eq!(
            cues,
            vec![
                cue(1, 10_250, 12_500, "Short form"),
                cue(2, 3_723_004, 3_725_000, "Long form"),
            ]
        );
    }

    #[test]
    fn parse_vtt_without_header_and_with_note_only_start() {
        let content = "NOTE just a comment\n\n\
            00:00:01.000 --> 00:00:02.000\n\
            Bare cue\n";
        let cues = parse(content, Some(SubtitleFormat::Vtt)).expect("parse vtt");
        assert_eq!(cues, vec![cue(1, 1_000, 2_000, "Bare cue")]);
    }

    #[test]
    fn parse_vtt_clamps_inverted_and_rejects_bad_timestamps() {
        let inverted = "WEBVTT\n\n00:00:05.000 --> 00:00:02.000\nBack\n";
        let cues = parse(inverted, Some(SubtitleFormat::Vtt)).expect("parse vtt");
        assert_eq!(cues, vec![cue(1, 5_000, 5_000, "Back")]);

        for bad in [
            "WEBVTT\n\n00:99.000 --> 00:00:01.000\nBad minutes\n",
            "WEBVTT\n\n00:00:01,000 --> 00:00:02,000\nComma timestamps\n",
            "WEBVTT\n\nbad --> worse\nGarbage\n",
        ] {
            let err = parse(bad, Some(SubtitleFormat::Vtt)).expect_err(bad);
            assert!(
                matches!(err, SubtitleError::InvalidTimestamp(_)),
                "{bad:?}: unexpected {err:?}"
            );
        }
    }

    // ----- ASS / SSA -------------------------------------------------------

    const ASS_SAMPLE: &str = "[Script Info]\n\
        Title: Sample\n\
        ScriptType: v4.00+\n\
        \n\
        [V4+ Styles]\n\
        Format: Name, Fontname, Fontsize\n\
        Style: Default,Arial,20\n\
        \n\
        [Events]\n\
        Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
        Dialogue: 0,0:00:01.50,0:00:04.00,Default,,0,0,0,,{\\an8}Top line\\NSecond, with comma\n\
        Comment: 0,0:00:04.50,0:00:05.00,Default,,0,0,0,,This comment is ignored\n\
        Dialogue: 0,0:00:05.00,0:00:06.25,Default,,0,0,0,,Hello\\hworld{\\pos(10,20)}!\n\
        Dialogue: 0,0:00:07.00,0:00:07.50,Default,,0,0,0,,   {\\i1}   {\\i0}\n";

    #[test]
    fn parse_ass_handles_overrides_escapes_commas_and_comments() {
        let cues = parse(ASS_SAMPLE, None).expect("parse ass");
        assert_eq!(
            cues,
            vec![
                cue(1, 1_500, 4_000, "Top line\nSecond, with comma"),
                cue(2, 5_000, 6_250, "Hello world!"),
            ]
        );
    }

    #[test]
    fn parse_ass_honours_reordered_format_columns() {
        let reordered = "[Events]\n\
            Format: End, Layer, Text, Start, Style\n\
            Dialogue: 0:00:04.00,0,Cue text,0:00:01.00,Default\n\
            \n\
            Format: Start, Text, End, Layer\n\
            Dialogue: 0:00:01.00,Hello, there,0:00:02.00,0\n";
        let cues = parse(reordered, Some(SubtitleFormat::Ass)).expect("parse ass");
        assert_eq!(
            cues,
            vec![
                cue(1, 1_000, 4_000, "Cue text"),
                cue(2, 1_000, 2_000, "Hello, there"),
            ]
        );
    }

    #[test]
    fn parse_ssa_handles_marked_prefix_and_soft_breaks() {
        let ssa = "[Script Info]\n\
            ScriptType: v4.00\n\
            \n\
            [Events]\n\
            Format: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
            Dialogue: Marked=0,0:00:02.00,0:00:03.50,Default,,0000,0000,0000,,{\\i1}SSA{\\i0} line\\nwith soft break\n";
        assert_eq!(detect_format(Some("movie.ssa"), ssa), SubtitleFormat::Ssa);
        let cues = parse(ssa, Some(SubtitleFormat::Ssa)).expect("parse ssa");
        assert_eq!(cues, vec![cue(1, 2_000, 3_500, "SSA line\nwith soft break")]);
    }

    #[test]
    fn parse_ass_clamps_inverted_ranges() {
        let content = "[Events]\n\
            Format: Start, End, Text\n\
            Dialogue: 0:00:05.00,0:00:03.00,Backwards\n";
        let cues = parse(content, Some(SubtitleFormat::Ass)).expect("parse ass");
        assert_eq!(cues, vec![cue(1, 5_000, 5_000, "Backwards")]);
    }

    #[test]
    fn parse_ass_drops_comments_other_sections_and_empty_text() {
        let content = "[V4+ Styles]\n\
            Format: Name, Fontname\n\
            Dialogue: 0:00:01.00,0:00:02.00,Not in events\n\
            \n\
            [Events]\n\
            Format: Layer, Start, End, Style, Text\n\
            Comment: 0,0:00:01.00,0:00:02.00,Default,not a cue\n\
            Dialogue: 0,0:00:03.00,0:00:04.00,Default,{\\an8}   \\N  \n";
        let dropped = parse(content, Some(SubtitleFormat::Ass)).expect("parse ass");
        assert!(dropped.is_empty(), "expected no cues, got {dropped:?}");
    }

    #[test]
    fn parse_ass_reports_structural_and_timestamp_errors() {
        let before_format = "[Events]\n\
            Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,No format yet\n";
        assert!(matches!(
            parse(before_format, Some(SubtitleFormat::Ass)),
            Err(SubtitleError::Parse(_))
        ));

        let missing_column = "[Events]\n\
            Format: Layer, Start, End, Style\n\
            Dialogue: 0,0:00:01.00,0:00:02.00,Default\n";
        assert!(matches!(
            parse(missing_column, Some(SubtitleFormat::Ass)),
            Err(SubtitleError::Parse(_))
        ));

        for bad_time in ["0:00:61.00", "0:00:01.5", "0:00:01", "bad"] {
            let content = format!(
                "[Events]\nFormat: Start, End, Text\nDialogue: {bad_time},0:00:02.00,Hello\n"
            );
            let err = parse(&content, Some(SubtitleFormat::Ass)).expect_err(&content);
            assert!(
                matches!(err, SubtitleError::InvalidTimestamp(_)),
                "{bad_time}: unexpected {err:?}"
            );
        }

        let too_few_fields = "[Events]\n\
            Format: Layer, Start, End, Style, Text\n\
            Dialogue: 0,0:00:01.00\n";
        assert!(matches!(
            parse(too_few_fields, Some(SubtitleFormat::Ass)),
            Err(SubtitleError::Parse(_))
        ));
    }

    // ----- output / conversion --------------------------------------------

    #[test]
    fn to_vtt_renders_header_timestamps_and_blank_lines() {
        let cues = vec![
            cue(1, 1_000, 2_500, "Hello\nWorld"),
            cue(2, 3_723_004, 3_725_000, "Next"),
        ];
        let expected = "WEBVTT\n\n\
            00:00:01.000 --> 00:00:02.500\n\
            Hello\n\
            World\n\
            \n\
            01:02:03.004 --> 01:02:05.000\n\
            Next\n";
        assert_eq!(to_vtt(&cues), expected);
        assert_eq!(to_vtt(&[]), "WEBVTT\n\n");
    }

    #[test]
    fn to_srt_renders_numbered_cues_with_comma_timestamps() {
        let cues = vec![
            cue(7, 1_000, 2_500, "Hello\nWorld"),
            cue(9, 3_723_004, 3_725_000, "Next"),
        ];
        let expected = "1\n\
            00:00:01,000 --> 00:00:02,500\n\
            Hello\n\
            World\n\
            \n\
            2\n\
            01:02:03,004 --> 01:02:05,000\n\
            Next\n";
        assert_eq!(to_srt(&cues), expected);
        assert_eq!(to_srt(&[]), "");
    }

    #[test]
    fn output_helpers_skip_empty_cues_and_drop_interior_blank_lines() {
        let cues = vec![
            cue(1, 0, 100, "   "),
            cue(2, 200, 300, "Line one\n\n\nLine two"),
            cue(3, 400, 500, "Line three"),
        ];
        let vtt = to_vtt(&cues);
        assert_eq!(
            vtt,
            "WEBVTT\n\n00:00:00.200 --> 00:00:00.300\nLine one\nLine two\n\n00:00:00.400 --> 00:00:00.500\nLine three\n"
        );
        let srt = to_srt(&cues);
        assert_eq!(
            srt,
            "1\n00:00:00,200 --> 00:00:00,300\nLine one\nLine two\n\n2\n00:00:00,400 --> 00:00:00,500\nLine three\n"
        );
        // Both outputs parse back cleanly.
        let from_vtt = parse(&vtt, Some(SubtitleFormat::Vtt)).expect("reparse vtt");
        assert_eq!(from_vtt.len(), 2);
        assert_eq!(from_vtt[0].text, "Line one\nLine two");
        let from_srt = parse(&srt, Some(SubtitleFormat::Srt)).expect("reparse srt");
        assert_eq!(from_srt.len(), 2);
    }

    #[test]
    fn to_vtt_escapes_arrow_sequences_in_payload_text() {
        let cues = vec![cue(1, 0, 1_000, "A --> B")];
        let vtt = to_vtt(&cues);
        assert!(vtt.contains("A --&gt; B"), "{vtt}");
        assert!(!vtt.lines().any(|line| line == "A --> B"));
    }

    #[test]
    fn convert_srt_to_vtt_produces_reparseable_webvtt() {
        let srt = "1\r\n\
            00:00:01,000 --> 00:00:03,500\r\n\
            Hello\r\n\
            world\r\n\
            \r\n\
            2\r\n\
            00:00:05,000 --> 00:00:06,250\r\n\
            Second\r\n";
        let vtt = convert_to_vtt(srt, None).expect("convert srt");
        assert!(vtt.starts_with("WEBVTT\n\n"));
        assert!(vtt.contains("00:00:01.000 --> 00:00:03.500\nHello\nworld\n"));
        assert!(vtt.contains("\n\n00:00:05.000 --> 00:00:06.250\nSecond\n"));

        let original = parse(srt, None).expect("parse original srt");
        let reparsed = parse(&vtt, Some(SubtitleFormat::Vtt)).expect("parse generated vtt");
        assert_eq!(original, reparsed);
    }

    #[test]
    fn convert_ass_to_vtt_roundtrips_cleaned_text() {
        let ass = "[Events]\n\
            Format: Layer, Start, End, Style, Text\n\
            Dialogue: 0,0:00:01.00,0:00:03.00,Default,{\\i1}Line one{\\i0}\\N\\NLine two\n";
        let vtt = convert_to_vtt(ass, None).expect("convert ass");
        assert!(vtt.starts_with("WEBVTT\n\n"));
        let cues = parse(&vtt, Some(SubtitleFormat::Vtt)).expect("parse converted vtt");
        assert_eq!(cues, vec![cue(1, 1_000, 3_000, "Line one\nLine two")]);
    }

    #[test]
    fn convert_rejects_oversized_input_with_too_large() {
        let oversized = "a".repeat(MAX_SUBTITLE_BYTES + 1);
        for err in [
            parse(&oversized, Some(SubtitleFormat::Srt)).expect_err("oversized srt must be rejected"),
            parse(&oversized, None).expect_err("oversized sniffed content must be rejected"),
            convert_to_vtt(&oversized, Some(SubtitleFormat::Vtt))
                .map(|_| ())
                .expect_err("oversized vtt conversion must be rejected"),
        ] {
            assert!(matches!(err, SubtitleError::TooLarge(_)), "unexpected: {err:?}");
        }
        // Detection stays infallible and independent of the size cap.
        assert_eq!(detect_format(None, &oversized), SubtitleFormat::Srt);

        // Exactly at the cap is accepted (spaces parse to zero cues).
        let at_limit = " ".repeat(MAX_SUBTITLE_BYTES);
        let cues = parse(&at_limit, Some(SubtitleFormat::Srt)).expect("cap boundary accepted");
        assert!(cues.is_empty());
    }

    #[test]
    fn plain_text_joins_non_empty_cues_with_blank_lines() {
        let cues = vec![
            cue(1, 0, 1, "Hello\nworld"),
            cue(2, 2, 3, "   "),
            cue(3, 4, 5, "  Second  "),
        ];
        assert_eq!(plain_text(&cues), "Hello\nworld\n\nSecond");
        assert_eq!(plain_text(&[]), "");
    }

    #[test]
    fn preview_and_parse_work_with_serde_shape() {
        // Compile-time check that Cue and SubtitleFormat expose the serde derives.
        fn assert_serde<T: serde::Serialize + for<'de> serde::Deserialize<'de>>() {}
        assert_serde::<Cue>();
        assert_serde::<SubtitleFormat>();
    }
}
