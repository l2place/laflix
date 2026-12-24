//! Automatic subtitle timing alignment.
//!
//! Given subtitle cue times and a PCM extract of the media audio, find the
//! constant offset to add to every cue so subtitle activity best matches
//! audible speech/activity. This is a lightweight audio-energy cross-correlation
//! (no external VAD): it works well when dialogue sits over quieter gaps/music
//! changes, and reports low confidence instead of guessing when it cannot find
//! a distinct peak. The player never applies a low-confidence shift.

use serde::{Deserialize, Serialize};

pub const SYNC_SAMPLE_RATE: u32 = 8_000;
pub const SYNC_FRAME_SAMPLES: usize = 400; // 50 ms
pub const SYNC_FRAME_SECONDS: f64 = SYNC_FRAME_SAMPLES as f64 / SYNC_SAMPLE_RATE as f64;
pub const SYNC_MAX_WINDOW_SECONDS: f64 = 240.0;
pub const SYNC_MAX_OFFSET_SECONDS: f64 = 60.0;
const MIN_CONFIDENCE: f64 = 0.10;
const MIN_MARGIN: f64 = 0.02;
const PEAK_EXCLUSION_SECONDS: f64 = 2.0;
const MIN_ACTIVE_FRAMES: usize = 5;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCueTime {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSubtitleRequest {
    #[serde(default)]
    pub cues: Vec<SubtitleCueTime>,
    #[serde(default)]
    pub position_seconds: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSubtitleResult {
    /// Add this to every subtitle cue time; positive = show subtitles later.
    pub offset_seconds: f64,
    /// Normalised correlation of the best alignment peak (-1..1).
    pub confidence: f64,
    /// Lead of the best peak over the best far-away alternative peak.
    pub margin: f64,
    /// True when the peak is strong and clearly separated; only then should
    /// the player auto-apply `offset_seconds`.
    pub confident: bool,
    pub analyzed_seconds: f64,
    pub window_start_seconds: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct AlignmentOutcome {
    pub offset_seconds: f64,
    pub confidence: f64,
    pub margin: f64,
    pub confident: bool,
}

/// Merge overlapping/adjacent cue intervals. `intervals` are (start, end) in
/// seconds relative to the analysed audio window (may be negative).
pub fn merge_intervals(intervals: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut sorted: Vec<(f64, f64)> = intervals
        .iter()
        .copied()
        .filter(|(s, e)| s.is_finite() && e.is_finite() && *e > *s)
        .collect();
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (s, e) in sorted {
        if let Some(last) = merged.last_mut() {
            if s <= last.1 + 1e-6 {
                if e > last.1 {
                    last.1 = e;
                }
                continue;
            }
        }
        merged.push((s, e));
    }
    merged
}

/// Correlate subtitle activity with normalised audio log-energy across all
/// candidate offsets in `[-SYNC_MAX_OFFSET_SECONDS, +SYNC_MAX_OFFSET_SECONDS]`.
///
/// * `cues` — subtitle cue (start, end) in source media seconds.
/// * `samples` — mono 16-bit PCM at [`SYNC_SAMPLE_RATE`] starting at
///   `window_start` in source media seconds.
pub fn analyze_alignment(cues: &[(f64, f64)], samples: &[i16], window_start: f64, window_seconds: f64) -> AlignmentOutcome {
    let frames = samples.len() / SYNC_FRAME_SAMPLES;
    let duration = frames as f64 * SYNC_FRAME_SECONDS;
    if frames < MIN_ACTIVE_FRAMES || window_seconds <= 0.0 || duration <= 0.5 {
        return AlignmentOutcome { offset_seconds: 0.0, confidence: 0.0, margin: 0.0, confident: false };
    }

    // Log RMS per 50 ms frame, zero-mean / unit-variance normalised.
    let mut energy = Vec::with_capacity(frames);
    let inv = 1.0 / 32768.0_f64;
    for chunk in samples.chunks_exact(SYNC_FRAME_SAMPLES).take(frames) {
        let sum_sq: f64 = chunk.iter().map(|&s| {
            let v = s as f64 * inv;
            v * v
        }).sum();
        let rms = (sum_sq / SYNC_FRAME_SAMPLES as f64).sqrt();
        energy.push((rms + 1e-5).ln());
    }
    let mean = energy.iter().sum::<f64>() / frames as f64;
    let mut norm = Vec::with_capacity(frames);
    let mut energy_total = 0.0_f64;
    for e in &energy {
        let v = *e - mean;
        energy_total += v * v;
        norm.push(v);
    }
    if energy_total <= frames as f64 * 1e-4 {
        // Flat audio envelope: nothing to correlate against.
        return AlignmentOutcome { offset_seconds: 0.0, confidence: 0.0, margin: 0.0, confident: false };
    }
    let std = (energy_total / frames as f64).sqrt();
    // A nearly constant loudness (tone, steady music, hum) carries no timing
    // structure; without real dynamic range any peak would be random noise.
    if std < 0.25 {
        return AlignmentOutcome { offset_seconds: 0.0, confidence: 0.0, margin: 0.0, confident: false };
    }
    for v in &mut norm {
        *v /= std;
    }
    let energy_total_norm: f64 = norm.iter().map(|v| v * v).sum();
    let mut prefix = Vec::with_capacity(frames + 1);
    prefix.push(0.0_f64);
    for v in &norm {
        prefix.push(prefix.last().copied().unwrap_or(0.0) + v);
    }

    // Cue intervals relative to the audio window, padded by the search range.
    let relative: Vec<(f64, f64)> = cues
        .iter()
        .filter(|(s, e)| s.is_finite() && e.is_finite() && *e > *s)
        .map(|(s, e)| (s - window_start, e - window_start))
        .filter(|(s, e)| *e >= -SYNC_MAX_OFFSET_SECONDS && *s <= duration + SYNC_MAX_OFFSET_SECONDS)
        .collect();
    let merged = merge_intervals(&relative);
    if merged.is_empty() {
        return AlignmentOutcome { offset_seconds: 0.0, confidence: 0.0, margin: 0.0, confident: false };
    }

    // Cues covering almost the whole window carry no timing structure.
    let mut base_active = 0usize;
    for (s, e) in &merged {
        let start_i = ((*s / SYNC_FRAME_SECONDS) - 0.5).ceil().max(0.0).min(frames as f64) as usize;
        let end_i = ((*e / SYNC_FRAME_SECONDS) - 0.5).ceil().max(0.0).min(frames as f64) as usize;
        base_active += end_i.saturating_sub(start_i);
    }
    if base_active < MIN_ACTIVE_FRAMES || base_active as f64 > frames as f64 * 0.85 {
        return AlignmentOutcome { offset_seconds: 0.0, confidence: 0.0, margin: 0.0, confident: false };
    }

    let max_steps = (SYNC_MAX_OFFSET_SECONDS / SYNC_FRAME_SECONDS).round() as i32;
    let n = frames as f64;
    let mut scores = Vec::with_capacity((max_steps * 2 + 1) as usize);
    for k in -max_steps..=max_steps {
        let delta = k as f64 * SYNC_FRAME_SECONDS;
        let mut active_count = 0usize;
        let mut active_sum = 0.0_f64;
        for (s, e) in &merged {
            let shifted_s = s + delta;
            let shifted_e = e + delta;
            // Frame center time = (i + 0.5) * dt.
            let start_i = ((shifted_s / SYNC_FRAME_SECONDS) - 0.5).ceil();
            let end_i = ((shifted_e / SYNC_FRAME_SECONDS) - 0.5).ceil();
            if !start_i.is_finite() || !end_i.is_finite() {
                continue;
            }
            let start_i = start_i.max(0.0).min(n as f64) as usize;
            let end_i = end_i.max(0.0).min(n as f64) as usize;
            if end_i > start_i {
                active_count += end_i - start_i;
                active_sum += prefix[end_i] - prefix[start_i];
            }
        }
        if active_count < MIN_ACTIVE_FRAMES || active_count >= frames {
            scores.push(0.0);
            continue;
        }
        let p = active_count as f64 / n;
        let denom = (energy_total_norm * active_count as f64 * (1.0 - p)).sqrt();
        let score = if denom > 1e-9 { active_sum / denom } else { 0.0 };
        scores.push(score.clamp(-1.0, 1.0));
    }

    let (best_index, best_score) = scores
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, s)| (i, *s))
        .unwrap_or((max_steps as usize, 0.0));
    let exclusion_steps = (PEAK_EXCLUSION_SECONDS / SYNC_FRAME_SECONDS).round() as usize;
    let second_best = scores
        .iter()
        .enumerate()
        .filter(|(i, _)| i.abs_diff(best_index) > exclusion_steps)
        .map(|(_, s)| *s)
        .fold(f64::NEG_INFINITY, f64::max);
    let second_best = if second_best.is_finite() { second_best.max(0.0) } else { 0.0 };
    let margin = best_score - second_best;
    let offset = (best_index as i32 - max_steps) as f64 * SYNC_FRAME_SECONDS;
    let confident = best_score >= MIN_CONFIDENCE && margin >= MIN_MARGIN;
    AlignmentOutcome {
        offset_seconds: (offset * 1000.0).round() / 1000.0,
        confidence: (best_score * 1000.0).round() / 1000.0,
        margin: (margin * 1000.0).round() / 1000.0,
        confident,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 8 kHz mono PCM with tone bursts during the supplied absolute intervals.
    fn burst_pcm(seconds: f64, bursts: &[(f64, f64)]) -> Vec<i16> {
        let total = (seconds * SYNC_SAMPLE_RATE as f64).round() as usize;
        let mut samples = Vec::with_capacity(total);
        for i in 0..total {
            let t = i as f64 / SYNC_SAMPLE_RATE as f64;
            let active = bursts.iter().any(|(s, e)| t >= *s && t < *e);
            let v = if active {
                (0.6 * (2.0 * std::f64::consts::PI * 440.0 * t).sin() * 32767.0) as i16
            } else {
                0
            };
            samples.push(v);
        }
        samples
    }

    #[test]
    fn delayed_cues_are_matched_to_audio_bursts() {
        let bursts = [(2.0, 3.0), (5.0, 6.0), (8.0, 9.0), (11.0, 12.0)];
        let pcm = burst_pcm(14.0, &bursts);
        // Subtitles are 1.5 s late relative to the speech bursts.
        let cues: Vec<(f64, f64)> = bursts.iter().map(|(s, e)| (s + 1.5, e + 1.5)).collect();
        let out = analyze_alignment(&cues, &pcm, 0.0, 14.0);
        assert!(out.confident, "{out:?}");
        assert!((out.offset_seconds + 1.5).abs() <= 0.15, "{out:?}");
        assert!(out.confidence > 0.5, "{out:?}");
    }

    #[test]
    fn early_cues_shift_later() {
        let bursts = [(3.0, 4.0), (6.0, 7.0), (9.0, 10.0), (12.0, 13.0)];
        let pcm = burst_pcm(15.0, &bursts);
        let cues: Vec<(f64, f64)> = bursts.iter().map(|(s, e)| (s - 2.0, e - 2.0)).collect();
        let out = analyze_alignment(&cues, &pcm, 0.0, 15.0);
        assert!(out.confident, "{out:?}");
        assert!((out.offset_seconds - 2.0).abs() <= 0.15, "{out:?}");
    }

    #[test]
    fn flat_audio_or_full_coverage_is_not_confident() {
        let flat = vec![0_i16; SYNC_SAMPLE_RATE as usize * 12];
        let cues = [(1.0, 2.0), (4.0, 5.0), (7.0, 8.0)];
        let out = analyze_alignment(&cues, &flat, 0.0, 12.0);
        assert!(!out.confident);
        assert_eq!(out.confidence, 0.0);

        let bursts = [(2.0, 3.0), (5.0, 6.0), (8.0, 9.0)];
        let pcm = burst_pcm(12.0, &bursts);
        let everywhere = vec![(0.0, 12.0)];
        let out = analyze_alignment(&everywhere, &pcm, 0.0, 12.0);
        assert!(!out.confident);
    }

    #[test]
    fn constant_tone_is_not_confident() {
        let total = (SYNC_SAMPLE_RATE as f64 * 12.0) as usize;
        let tone: Vec<i16> = (0..total)
            .map(|i| {
                let t = i as f64 / SYNC_SAMPLE_RATE as f64;
                (0.5 * (2.0 * std::f64::consts::PI * 440.0 * t).sin() * 32767.0) as i16
            })
            .collect();
        let cues = [(1.0, 2.0), (4.0, 5.0), (7.0, 8.0)];
        let out = analyze_alignment(&cues, &tone, 0.0, 12.0);
        assert!(!out.confident, "{out:?}");
    }

    #[test]
    fn merges_overlapping_and_out_of_order_cues() {
        let merged = merge_intervals(&[(5.0, 6.0), (1.0, 2.0), (1.5, 3.0), (6.0, 7.0)]);
        assert_eq!(merged, vec![(1.0, 3.0), (5.0, 7.0)]);
    }
}
