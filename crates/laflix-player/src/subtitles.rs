use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::{no_console_window, resolve_ffmpeg};

/// One timed subtitle cue parsed from SRT or WebVTT.
#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleCue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

pub fn parse_subtitles(bytes: &[u8]) -> Vec<SubtitleCue> {
    let raw = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = String::from_utf8_lossy(raw);
    parse_subtitle_str(&text)
}

pub fn parse_subtitle_str(input: &str) -> Vec<SubtitleCue> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    let mut block: Vec<&str> = Vec::new();
    for line in normalized.split('\n').chain(std::iter::once("")) {
        if line.trim().is_empty() {
            if !block.is_empty() {
                if let Some(cue) = parse_block(&block) {
                    cues.push(cue);
                }
                block.clear();
            }
        } else {
            block.push(line);
        }
    }
    cues.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    cues
}

fn parse_block(lines: &[&str]) -> Option<SubtitleCue> {
    let first = lines.first()?.trim();
    if first.starts_with("WEBVTT")
        || first.starts_with("NOTE")
        || first.starts_with("STYLE")
        || first.starts_with("REGION")
    {
        return None;
    }
    let timing_index = lines.iter().position(|line| line.contains("-->"))?;
    let timing = lines[timing_index];
    let (left, right) = timing.split_once("-->")?;
    let start = parse_timestamp(left)?;
    let end_token = right.split_whitespace().next()?;
    let end = parse_timestamp(end_token)?;
    if !start.is_finite() || !end.is_finite() || end <= start {
        return None;
    }
    let raw_text = lines[timing_index + 1..].join("\n");
    let text = clean_subtitle_text(&raw_text);
    if text.is_empty() {
        return None;
    }
    Some(SubtitleCue { start, end, text })
}

fn parse_timestamp(token: &str) -> Option<f64> {
    let token = token.trim().replace(',', ".");
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let (hours, minutes, seconds) = if parts.len() == 3 {
        (
            parts[0].parse::<f64>().ok()?,
            parts[1].parse::<f64>().ok()?,
            parts[2].parse::<f64>().ok()?,
        )
    } else {
        (
            0.0,
            parts[0].parse::<f64>().ok()?,
            parts[1].parse::<f64>().ok()?,
        )
    };
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

fn clean_subtitle_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    let mut in_braces = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            '{' => in_braces = true,
            '}' => in_braces = false,
            _ if !in_tag && !in_braces => out.push(ch),
            _ => {}
        }
    }
    out = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");
    out.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Text for the cue active at `position` after applying `offset_ms`
/// (positive offset delays subtitles, negative shows them earlier).
pub fn active_subtitle_text(cues: &[SubtitleCue], position: f64, offset_ms: i32) -> Option<String> {
    if cues.is_empty() {
        return None;
    }
    let t = position - offset_ms as f64 / 1000.0;
    let idx = cues.partition_point(|cue| cue.start <= t);
    let mut texts: Vec<&str> = Vec::new();
    // Walk back over the few most recent cues; handles overlapping cues too.
    let mut i = idx;
    while i > 0 {
        i -= 1;
        let cue = &cues[i];
        if cue.start + 8.0 < t && !texts.is_empty() {
            break;
        }
        if cue.start <= t && t < cue.end {
            texts.push(&cue.text);
        }
        if t - cue.start > 12.0 {
            break;
        }
    }
    if texts.is_empty() {
        None
    } else {
        texts.reverse();
        Some(texts.join("\n"))
    }
}

/// Pick the subtitle delay (ms) that best aligns cue starts with detected
/// non-silent speech onsets. Returns None when the evidence is too thin.
pub fn estimate_auto_sync_offset(cues: &[SubtitleCue], speech_onsets: &[f64]) -> Option<i32> {
    if cues.len() < 3 || speech_onsets.is_empty() {
        return None;
    }
    let mut bins: HashMap<i64, Vec<f64>> = HashMap::new();
    let mut considered = 0usize;
    for cue in cues.iter().filter(|cue| cue.start <= 150.0) {
        let Some(nearest) = speech_onsets.iter().copied().min_by(|a, b| {
            (a - cue.start)
                .abs()
                .partial_cmp(&(b - cue.start).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        }) else {
            continue;
        };
        let delta = nearest - cue.start;
        if delta.abs() > 8.0 {
            continue;
        }
        considered += 1;
        let bin = (delta / 0.2).round() as i64;
        bins.entry(bin).or_default().push(delta);
    }
    if considered < 3 {
        return None;
    }
    let (_, values) = bins
        .into_iter()
        .max_by_key(|(_, values)| (values.len(), std::cmp::Reverse(0)))?;
    if values.len() < 3 || values.len() * 4 < considered {
        return None;
    }
    let mut values = values;
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = values[values.len() / 2];
    Some((median * 1000.0).round() as i32)
}

/// Extract non-silent onset times from FFmpeg `silencedetect` log output.
pub fn parse_silence_onsets(log: &str) -> Vec<f64> {
    let mut onsets: Vec<f64> = Vec::new();
    let mut last_silence_end = 0.0f64;
    let mut first_silence_start: Option<f64> = None;
    let mut silence_end_seen = false;
    for line in log.lines() {
        if let Some(pos) = line.find("silence_start:") {
            if let Ok(value) = line[pos + "silence_start:".len()..]
                .split_whitespace()
                .next()
                .unwrap_or("")
                .parse::<f64>()
            {
                if first_silence_start.is_none() {
                    first_silence_start = Some(value);
                }
            }
        } else if let Some(pos) = line.find("silence_end:") {
            if let Ok(value) = line[pos + "silence_end:".len()..]
                .split_whitespace()
                .next()
                .unwrap_or("")
                .parse::<f64>()
            {
                last_silence_end = value.max(last_silence_end);
                silence_end_seen = true;
                onsets.push(value);
            }
        }
    }
    let _ = silence_end_seen;
    if let Some(first) = first_silence_start {
        if first > 0.25 {
            onsets.push(0.0);
        }
    }
    let _ = last_silence_end;
    onsets.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut deduped: Vec<f64> = Vec::new();
    for onset in onsets {
        if onset >= 0.0 && deduped.last().map(|l| onset - *l >= 0.15).unwrap_or(true) {
            deduped.push(onset);
        }
    }
    deduped
}

/// Run a bounded FFmpeg silencedetect pass over the first 150 s of a stream
/// and infer a subtitle offset from cue starts aligned to speech onsets.
pub fn run_auto_sync(ffmpeg: &Path, url: &str, cues: &[SubtitleCue]) -> Option<i32> {
    if cues.len() < 3 {
        return None;
    }
    let mut command = Command::new(ffmpeg);
    command
        .arg("-hide_banner")
        .arg("-nostdin")
        .arg("-loglevel")
        .arg("info")
        .arg("-t")
        .arg("150")
        .arg("-rw_timeout")
        .arg("20000000")
        .arg("-i")
        .arg(url)
        .arg("-vn")
        .arg("-sn")
        .arg("-dn")
        .arg("-af")
        .arg("silencedetect=noise=-32dB:d=0.25")
        .arg("-f")
        .arg("null")
        .arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_console_window(&mut command);
    let mut child = command.spawn().ok()?;
    let stderr = child.stderr.take()?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut log = String::new();
        let mut buffer = [0u8; 4096];
        let mut stderr = stderr;
        loop {
            match stderr.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    log.push_str(&String::from_utf8_lossy(&buffer[..count]));
                    if log.len() > 256 * 1024 {
                        let cut = log.len() - 256 * 1024;
                        log.drain(..cut);
                    }
                }
            }
        }
        log
    });
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => break,
        }
    }
    let log = reader.join().unwrap_or_default();
    let onsets = parse_silence_onsets(&log);
    estimate_auto_sync_offset(cues, &onsets)
}

pub fn run_auto_sync_for_url(url: &str, cues: &[SubtitleCue]) -> Option<i32> {
    let ffmpeg = resolve_ffmpeg()?;
    run_auto_sync(&ffmpeg, url, cues)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_srt_and_vtt() {
        let srt = "1\r\n00:00:01,000 --> 00:00:03,500\r\n<i>Hello</i> there\r\n\r\n2\r\n00:00:04,000 --> 00:00:05,000\r\nLine one\r\nLine two\r\n";
        let cues = parse_subtitle_str(srt);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "Hello there");
        assert!((cues[0].end - 3.5).abs() < 1e-6);
        assert_eq!(cues[1].text, "Line one\nLine two");

        let vtt = "WEBVTT\n\n00:01.000 --> 00:02.000 align:middle\n{\\an8}Top &amp; bottom\n";
        let cues = parse_subtitle_str(vtt);
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].text, "Top & bottom");
        assert!((cues[0].start - 1.0).abs() < 1e-6);
    }

    #[test]
    fn active_text_respects_offset_and_overlap() {
        let cues = vec![
            SubtitleCue {
                start: 1.0,
                end: 3.0,
                text: "first".into(),
            },
            SubtitleCue {
                start: 2.0,
                end: 4.0,
                text: "second".into(),
            },
            SubtitleCue {
                start: 5.0,
                end: 6.0,
                text: "third".into(),
            },
        ];
        assert_eq!(active_subtitle_text(&cues, 0.5, 0), None);
        assert_eq!(
            active_subtitle_text(&cues, 2.5, 0).as_deref(),
            Some("first\nsecond")
        );
        // +1000 ms delay moves the cue one second later.
        assert_eq!(
            active_subtitle_text(&cues, 2.5, 1000).as_deref(),
            Some("first")
        );
        assert_eq!(
            active_subtitle_text(&cues, 6.0, 1000).as_deref(),
            Some("third")
        );
    }

    #[test]
    fn auto_sync_estimates_delay() {
        let cues: Vec<SubtitleCue> = (0..10)
            .map(|i| SubtitleCue {
                start: 10.0 + i as f64 * 6.0,
                end: 12.0 + i as f64 * 6.0,
                text: "line".into(),
            })
            .collect();
        let onsets: Vec<f64> = cues.iter().map(|c| c.start + 1.5).collect();
        let offset = estimate_auto_sync_offset(&cues, &onsets).expect("offset");
        assert!((offset - 1500).abs() <= 150, "offset was {offset}");

        let noisy: Vec<f64> = vec![0.5, 20.0, 62.0, 100.0];
        assert_eq!(estimate_auto_sync_offset(&cues, &noisy), None);
    }

    #[test]
    fn parses_silence_onsets() {
        let log = "[silencedetect @ 0x1] silence_start: 1.0\n\
                   [silencedetect @ 0x1] silence_end: 2.5 | silence_duration: 1.5\n\
                   [silencedetect @ 0x1] silence_start: 4.0\n\
                   [silencedetect @ 0x1] silence_end: 4.6 | silence_duration: 0.6\n";
        let onsets = parse_silence_onsets(log);
        assert_eq!(onsets, vec![0.0, 2.5, 4.6]);
    }
}
