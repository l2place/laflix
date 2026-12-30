mod subtitles;
pub use subtitles::{
    active_subtitle_text, estimate_auto_sync_offset, parse_silence_onsets, parse_subtitle_str,
    parse_subtitles, run_auto_sync, run_auto_sync_for_url, SubtitleCue,
};

use std::collections::VecDeque;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use laflix_core::{clamp_playback_speed, LaflixError, Result};

const VIDEO_WIDTH: usize = 1280;
const VIDEO_HEIGHT: usize = 720;
const VIDEO_FPS: f64 = 30.0;

#[derive(Debug, Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlaybackState {
    Playing,
    Paused,
    Ended,
    Error(String),
}

/// Native playback engine: FFmpeg child processes decode video and audio,
/// video frames are handed to the UI as RGBA, audio goes out through cpal.
pub struct NativePlayer {
    url: String,
    pub title: String,
    ffmpeg: Option<PathBuf>,
    ffprobe: Option<PathBuf>,
    state: PlaybackState,
    processes: Vec<Arc<Mutex<Child>>>,
    audio_stream: Option<cpal::Stream>,
    latest_frame: Arc<Mutex<Option<Frame>>>,
    frames_seen: Arc<AtomicU64>,
    ended: Arc<AtomicBool>,
    stderr_tail: Arc<Mutex<String>>,
    generation: Arc<AtomicU64>,
    duration: Arc<Mutex<Option<f64>>>,
    bitrate: Arc<AtomicU64>,
    duration_probed: bool,
    progress_path: Option<PathBuf>,
    speed: f64,
    volume: Arc<AtomicU32>,
    start_offset: f64,
    paused_position: f64,
    started_at: Instant,
}

impl NativePlayer {
    pub fn new(url: impl Into<String>, title: impl Into<String>) -> Self {
        let volume = AtomicU32::new(0.8f32.to_bits());
        Self {
            url: url.into(),
            title: title.into(),
            ffmpeg: find_ffmpeg(),
            ffprobe: find_ffprobe(),
            state: PlaybackState::Paused,
            processes: Vec::new(),
            audio_stream: None,
            latest_frame: Arc::new(Mutex::new(None)),
            frames_seen: Arc::new(AtomicU64::new(0)),
            ended: Arc::new(AtomicBool::new(false)),
            stderr_tail: Arc::new(Mutex::new(String::new())),
            generation: Arc::new(AtomicU64::new(0)),
            duration: Arc::new(Mutex::new(None)),
            bitrate: Arc::new(AtomicU64::new(0)),
            duration_probed: false,
            progress_path: None,
            speed: 1.0,
            volume: Arc::new(volume),
            start_offset: 0.0,
            paused_position: 0.0,
            started_at: Instant::now(),
        }
    }

    pub fn start(&mut self, start_seconds: f64, volume: f32) -> Result<()> {
        self.set_volume(volume);
        if !self.duration_probed {
            self.duration_probed = true;
            self.probe_duration();
        }
        self.spawn_at(start_seconds.max(0.0))
    }

    pub fn seek(&mut self, seconds: f64) -> Result<()> {
        let target = self.clamp_position(seconds);
        if self.state == PlaybackState::Paused {
            self.paused_position = target;
            self.start_offset = target;
            Ok(())
        } else {
            self.spawn_at(target)
        }
    }

    pub fn toggle_pause(&mut self) -> Result<()> {
        match self.state {
            PlaybackState::Playing => {
                let position = self.position();
                self.kill_processes();
                self.paused_position = position;
                self.state = PlaybackState::Paused;
                Ok(())
            }
            PlaybackState::Paused => self.spawn_at(self.paused_position),
            PlaybackState::Ended | PlaybackState::Error(_) => self.spawn_at(0.0),
        }
    }

    pub fn stop(&mut self) {
        self.kill_processes();
        self.state = PlaybackState::Ended;
    }

    pub fn set_volume(&self, volume: f32) {
        let clamped = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.volume.store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }

    pub fn state(&self) -> &PlaybackState {
        &self.state
    }

    pub fn duration(&self) -> Option<f64> {
        *self.duration.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Container/stream bit rate in bits per second when FFprobe reports one.
    pub fn bitrate(&self) -> Option<f64> {
        let bits = self.bitrate.load(Ordering::Relaxed);
        if bits == 0 {
            None
        } else {
            Some(f64::from_bits(bits))
        }
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// FFmpeg's reported output-timeline rate (`speed=1.02x`) from -progress.
    pub fn decode_speed(&self) -> Option<f64> {
        let path = self.progress_path.as_ref()?;
        let text = std::fs::read_to_string(path).ok()?;
        parse_progress_speed(&text)
    }

    /// Effective source-time rate relative to real time (decode rate × playback speed).
    pub fn source_rate(&self) -> Option<f64> {
        let decode = self.decode_speed()?;
        Some(decode * self.speed)
    }

    pub fn set_speed(&mut self, speed: f64) -> Result<()> {
        let speed = clamp_playback_speed(speed);
        if (speed - self.speed).abs() < 0.001 {
            return Ok(());
        }
        if self.state == PlaybackState::Playing {
            let position = self.position();
            self.speed = speed;
            self.spawn_at(position)
        } else {
            self.speed = speed;
            Ok(())
        }
    }

    /// Position in source seconds. Derived from FFmpeg's progress output when
    /// available (scaled by playback speed), with a wall-clock fallback.
    pub fn position(&self) -> f64 {
        match self.state {
            PlaybackState::Playing => {
                if let Some(out_time) = self.progress_out_time() {
                    let raw = self.start_offset + out_time * self.speed;
                    self.clamp_position(raw)
                } else {
                    let raw =
                        self.start_offset + self.started_at.elapsed().as_secs_f64() * self.speed;
                    self.clamp_position(raw)
                }
            }
            PlaybackState::Paused => self.paused_position,
            PlaybackState::Ended => self
                .duration()
                .map(|d| self.clamp_position(d))
                .unwrap_or(self.clamp_position(self.paused_position)),
            PlaybackState::Error(_) => self.clamp_position(self.paused_position),
        }
    }

    fn progress_out_time(&self) -> Option<f64> {
        let path = self.progress_path.as_ref()?;
        let text = std::fs::read_to_string(path).ok()?;
        parse_progress_out_time(&text)
    }

    pub fn take_frame(&self) -> Option<Frame> {
        self.latest_frame
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    /// Call periodically from the UI loop to fold decoder state into the
    /// public state machine.
    pub fn refresh(&mut self) {
        if self.state != PlaybackState::Playing {
            return;
        }
        if !self.ended.load(Ordering::Acquire) {
            return;
        }
        let frames = self.frames_seen.load(Ordering::Acquire);
        if frames == 0 {
            let tail = self
                .stderr_tail
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .trim()
                .to_string();
            self.paused_position = self.position();
            self.state = PlaybackState::Error(if tail.is_empty() {
                "FFmpeg produced no video frames".into()
            } else {
                tail
            });
            self.kill_processes();
        } else {
            self.paused_position = self.position();
            self.state = PlaybackState::Ended;
            self.kill_processes();
        }
    }

    fn clamp_position(&self, position: f64) -> f64 {
        let position = position.max(0.0);
        match self.duration() {
            Some(duration) if duration > 0.0 => position.min(duration),
            _ => position,
        }
    }

    fn spawn_at(&mut self, start_seconds: f64) -> Result<()> {
        let ffmpeg = self.ffmpeg.clone().ok_or_else(|| {
            LaflixError::Playback(
                "FFmpeg was not found. Install FFmpeg or set LAFLIX_FFMPEG_PATH.".into(),
            )
        })?;

        self.kill_processes();
        self.started_at = Instant::now();
        self.start_offset = start_seconds;
        self.paused_position = start_seconds;
        self.ended.store(false, Ordering::Release);
        self.frames_seen.store(0, Ordering::Release);
        {
            let mut tail = self.stderr_tail.lock().unwrap_or_else(|e| e.into_inner());
            tail.clear();
        }
        self.generation.fetch_add(1, Ordering::AcqRel);
        let generation = self.generation.load(Ordering::Acquire);
        self.latest_frame
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let progress_path = std::env::temp_dir().join(format!(
            "laflix-progress-{}-{}.txt",
            std::process::id(),
            generation
        ));
        let _ = std::fs::remove_file(&progress_path);
        self.progress_path = Some(progress_path.clone());
        let speed = self.speed;

        let (audio_stream, audio_handle) = match setup_audio(self.volume.clone()) {
            Some((stream, handle)) => (Some(stream), Some(handle)),
            None => (None, None),
        };
        self.audio_stream = audio_stream;

        let mut video_cmd = Command::new(&ffmpeg);
        video_cmd
            .arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-nostdin")
            .arg("-progress")
            .arg(&progress_path);
        if start_seconds > 0.1 {
            video_cmd.arg("-ss").arg(format!("{start_seconds:.3}"));
        }
        let video_filter = format!(
            "setpts=(PTS-STARTPTS)/{speed:.4},fps={VIDEO_FPS},scale={VIDEO_WIDTH}:{VIDEO_HEIGHT}:force_original_aspect_ratio=decrease,pad={VIDEO_WIDTH}:{VIDEO_HEIGHT}:(ow-iw)/2:(oh-ih)/2"
        );
        video_cmd
            .arg("-i")
            .arg(&self.url)
            .arg("-map")
            .arg("0:v:0?")
            .arg("-an")
            .arg("-sn")
            .arg("-dn")
            .arg("-vf")
            .arg(&video_filter)
            .arg("-r")
            .arg(VIDEO_FPS.to_string())
            .arg("-pix_fmt")
            .arg("rgba")
            .arg("-f")
            .arg("rawvideo")
            .arg("pipe:1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        no_console_window(&mut video_cmd);
        let mut video_child = video_cmd
            .spawn()
            .map_err(|err| LaflixError::Playback(format!("could not start FFmpeg: {err}")))?;
        let video_stdout = video_child.stdout.take();
        let video_stderr = video_child.stderr.take();
        let video_handle = Arc::new(Mutex::new(video_child));
        self.processes.push(video_handle);

        if let Some(stderr) = video_stderr {
            let tail = self.stderr_tail.clone();
            thread::spawn(move || drain_stderr(stderr, tail));
        }
        if let Some(stdout) = video_stdout {
            let frame_slot = self.latest_frame.clone();
            let frames_seen = self.frames_seen.clone();
            let ended = self.ended.clone();
            let generation_counter = self.generation.clone();
            thread::spawn(move || {
                read_video_frames(
                    stdout,
                    frame_slot,
                    frames_seen,
                    ended,
                    generation_counter,
                    generation,
                );
            });
        }

        if let Some(audio_handle) = audio_handle {
            let mut audio_cmd = Command::new(&ffmpeg);
            audio_cmd
                .arg("-hide_banner")
                .arg("-loglevel")
                .arg("error")
                .arg("-nostdin");
            if start_seconds > 0.1 {
                audio_cmd.arg("-ss").arg(format!("{start_seconds:.3}"));
            }
            let audio_filter = atempo_filter(speed);
            audio_cmd
                .arg("-i")
                .arg(&self.url)
                .arg("-map")
                .arg("0:a:0?")
                .arg("-vn")
                .arg("-sn")
                .arg("-dn")
                .arg("-af")
                .arg(&audio_filter)
                .arg("-f")
                .arg("s16le")
                .arg("-ac")
                .arg(audio_handle.channels.to_string())
                .arg("-ar")
                .arg(audio_handle.sample_rate.to_string())
                .arg("pipe:1")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            no_console_window(&mut audio_cmd);
            match audio_cmd.spawn() {
                Ok(mut audio_child) => {
                    let stdout = audio_child.stdout.take();
                    self.processes.push(Arc::new(Mutex::new(audio_child)));
                    if let Some(stdout) = stdout {
                        let queue = audio_handle.queue.clone();
                        let max_samples =
                            audio_handle.sample_rate as usize * audio_handle.channels as usize;
                        let sample_rate = audio_handle.sample_rate;
                        let channels = audio_handle.channels;
                        let frames_seen = self.frames_seen.clone();
                        thread::spawn(move || {
                            read_audio(
                                stdout,
                                queue,
                                max_samples,
                                sample_rate,
                                channels,
                                &frames_seen,
                            )
                        });
                    }
                }
                Err(_) => {
                    self.audio_stream = None;
                }
            }
        }

        self.state = PlaybackState::Playing;
        Ok(())
    }

    fn kill_processes(&mut self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.audio_stream = None;
        if let Some(path) = self.progress_path.take() {
            let _ = std::fs::remove_file(path);
        }
        for process in self.processes.drain(..) {
            if let Ok(mut child) = process.lock() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    fn probe_duration(&self) {
        let Some(ffprobe) = self.ffprobe.clone() else {
            return;
        };
        let url = self.url.clone();
        let duration = self.duration.clone();
        let bitrate = self.bitrate.clone();
        thread::spawn(move || {
            let mut cmd = Command::new(ffprobe);
            cmd.arg("-v")
                .arg("error")
                .arg("-show_entries")
                .arg("format=duration,bit_rate")
                .arg("-of")
                .arg("default=noprint_wrappers=1")
                .arg(&url);
            no_console_window(&mut cmd);
            let output = cmd.output();
            if let Ok(output) = output {
                if output.status.success() {
                    let text = String::from_utf8_lossy(&output.stdout);
                    for line in text.lines() {
                        let Some((key, value)) = line.split_once('=') else {
                            continue;
                        };
                        let value = value.trim();
                        match key.trim() {
                            "duration" => {
                                if let Ok(seconds) = value.parse::<f64>() {
                                    if seconds.is_finite() && seconds > 0.0 {
                                        *duration.lock().unwrap_or_else(|e| e.into_inner()) =
                                            Some(seconds);
                                    }
                                }
                            }
                            "bit_rate" => {
                                if let Ok(bits) = value.parse::<f64>() {
                                    if bits.is_finite() && bits > 0.0 {
                                        bitrate.store(bits.to_bits(), Ordering::Relaxed);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        });
    }
}

fn atempo_filter(speed: f64) -> String {
    let mut remaining = speed.clamp(0.25, 100.0);
    let mut factors: Vec<f64> = Vec::new();
    while remaining > 2.0 {
        factors.push(2.0);
        remaining /= 2.0;
    }
    while remaining < 0.5 {
        factors.push(0.5);
        remaining /= 0.5;
    }
    factors.push(remaining);
    factors
        .iter()
        .map(|factor| format!("atempo={factor:.6}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_progress_out_time(text: &str) -> Option<f64> {
    let mut out_time_us: Option<f64> = None;
    let mut out_time: Option<f64> = None;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "out_time_us" => {
                if let Ok(us) = value.parse::<i64>() {
                    if us >= 0 {
                        out_time_us = Some(us as f64 / 1_000_000.0);
                    }
                }
            }
            "out_time" => {
                out_time = parse_clock_time(value);
            }
            _ => {}
        }
    }
    out_time_us.or(out_time)
}

fn parse_clock_time(value: &str) -> Option<f64> {
    let mut parts = value.split(':');
    let hours = parts.next()?.parse::<f64>().ok()?;
    let minutes = parts.next()?.parse::<f64>().ok()?;
    let seconds = parts.next()?.parse::<f64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

fn parse_progress_speed(text: &str) -> Option<f64> {
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "speed" {
            let raw = value.trim().trim_end_matches('x').trim();
            if let Ok(speed) = raw.parse::<f64>() {
                if speed.is_finite() && speed > 0.0 {
                    return Some(speed);
                }
            }
        }
    }
    None
}

impl Drop for NativePlayer {
    fn drop(&mut self) {
        self.kill_processes();
    }
}

fn read_video_frames(
    mut stdout: impl Read,
    frame_slot: Arc<Mutex<Option<Frame>>>,
    frames_seen: Arc<AtomicU64>,
    ended: Arc<AtomicBool>,
    generation_counter: Arc<AtomicU64>,
    generation: u64,
) {
    let frame_bytes = VIDEO_WIDTH * VIDEO_HEIGHT * 4;
    let frame_interval = Duration::from_secs_f64(1.0 / VIDEO_FPS);
    let mut next_frame = Instant::now();
    loop {
        let mut buffer = vec![0u8; frame_bytes];
        if let Err(err) = stdout.read_exact(&mut buffer) {
            if err.kind() != std::io::ErrorKind::UnexpectedEof {
                // A killed decoder also lands here; only flag when current.
            }
            break;
        }
        if generation_counter.load(Ordering::Acquire) != generation {
            return;
        }
        let now = Instant::now();
        if next_frame > now {
            thread::sleep(next_frame - now);
        } else if now.duration_since(next_frame) > Duration::from_millis(250) {
            next_frame = now;
        }
        next_frame += frame_interval;
        if generation_counter.load(Ordering::Acquire) != generation {
            return;
        }
        *frame_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(Frame {
            width: VIDEO_WIDTH,
            height: VIDEO_HEIGHT,
            rgba: buffer,
        });
        frames_seen.fetch_add(1, Ordering::AcqRel);
    }
    if generation_counter.load(Ordering::Acquire) == generation {
        ended.store(true, Ordering::Release);
    }
}

fn drain_stderr(mut stderr: impl Read, tail: Arc<Mutex<String>>) {
    let mut buffer = [0u8; 4096];
    loop {
        match stderr.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                let mut slot = tail.lock().unwrap_or_else(|e| e.into_inner());
                slot.push_str(&String::from_utf8_lossy(&buffer[..count]));
                if slot.len() > 8192 {
                    let cut = slot.len() - 8192;
                    slot.drain(..cut);
                }
            }
        }
    }
}

fn read_audio(
    mut stdout: impl Read,
    queue: Arc<Mutex<VecDeque<f32>>>,
    max_samples: usize,
    sample_rate: u32,
    channels: u16,
    frames_seen: &Arc<AtomicU64>,
) {
    // Hold audio until the first video frame lands so picture and sound begin together.
    let wait_started = Instant::now();
    while frames_seen.load(Ordering::Acquire) == 0
        && wait_started.elapsed() < Duration::from_secs(6)
    {
        thread::sleep(Duration::from_millis(5));
    }
    let bytes_per_second = (sample_rate as f64 * channels as f64 * 2.0).max(1.0);
    let frame_size = (channels as usize).max(1) * 2;
    // Read ~20 ms chunks and pace at the device consumption rate so the queue
    // stays near real-time at every playback speed (atempo handles the rest).
    let chunk_frames = (sample_rate as usize / 50).max(1);
    let chunk_bytes = (chunk_frames * frame_size).min(16384);
    let mut buffer = vec![0u8; chunk_bytes.max(2)];
    let started = Instant::now();
    let mut read_total = 0u64;
    loop {
        match stdout.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                let usable = count - (count % 2);
                read_total += count as u64;
                {
                    let mut slot = queue.lock().unwrap_or_else(|e| e.into_inner());
                    for chunk in buffer[..usable].as_chunks::<2>().0 {
                        let sample = i16::from_le_bytes(*chunk) as f32 / 32768.0;
                        slot.push_back(sample);
                    }
                    while slot.len() > max_samples {
                        slot.pop_front();
                    }
                }
                let target = Duration::from_secs_f64(read_total as f64 / bytes_per_second);
                let elapsed = started.elapsed();
                if target > elapsed + Duration::from_millis(12) {
                    thread::sleep(target - elapsed - Duration::from_millis(6));
                }
            }
        }
    }
}

struct AudioHandle {
    sample_rate: u32,
    channels: u16,
    queue: Arc<Mutex<VecDeque<f32>>>,
}

fn setup_audio(volume: Arc<AtomicU32>) -> Option<(cpal::Stream, AudioHandle)> {
    let host = cpal::default_host();
    let device = host.default_output_device()?;
    let supported = device.default_output_config().ok()?;
    let sample_format = supported.sample_format();
    let config = supported.config();
    let sample_rate = config.sample_rate.0;
    let channels = config.channels;
    let queue: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::new()));
    let callback_queue = queue.clone();

    let err_fn = |err| eprintln!("LAFLIX audio output error: {err}");
    let stream = match sample_format {
        cpal::SampleFormat::F32 => {
            let queue = callback_queue;
            let volume = volume.clone();
            device
                .build_output_stream(
                    &config,
                    move |data: &mut [f32], _| fill_samples(data, &queue, &volume, |value| value),
                    err_fn,
                    None,
                )
                .ok()?
        }
        cpal::SampleFormat::I16 => {
            let queue = callback_queue;
            let volume = volume.clone();
            device
                .build_output_stream(
                    &config,
                    move |data: &mut [i16], _| {
                        fill_samples(data, &queue, &volume, |value| {
                            (value.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
                        })
                    },
                    err_fn,
                    None,
                )
                .ok()?
        }
        cpal::SampleFormat::U16 => {
            let queue = callback_queue;
            let volume = volume.clone();
            device
                .build_output_stream(
                    &config,
                    move |data: &mut [u16], _| {
                        fill_samples(data, &queue, &volume, |value| {
                            ((value.clamp(-1.0, 1.0) * 0.5 + 0.5) * u16::MAX as f32) as u16
                        })
                    },
                    err_fn,
                    None,
                )
                .ok()?
        }
        _ => return None,
    };
    stream.play().ok()?;
    Some((
        stream,
        AudioHandle {
            sample_rate,
            channels,
            queue,
        },
    ))
}

fn fill_samples<T: Copy>(
    data: &mut [T],
    queue: &Arc<Mutex<VecDeque<f32>>>,
    volume: &Arc<AtomicU32>,
    convert: impl Fn(f32) -> T,
) {
    let gain = f32::from_bits(volume.load(Ordering::Relaxed));
    let mut slot = queue.lock().unwrap_or_else(|e| e.into_inner());
    for item in data.iter_mut() {
        let sample = slot.pop_front().unwrap_or(0.0) * gain;
        *item = convert(sample);
    }
}

pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("LAFLIX_FFMPEG_PATH") {
        let trimmed = explicit.trim().trim_matches('"').trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    if let Some(local) = local_ffmpeg_path() {
        if local.is_file() {
            return Some(local);
        }
    }
    find_on_path(if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    })
}

pub fn find_ffprobe() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("LAFLIX_FFPROBE_PATH") {
        let trimmed = explicit.trim().trim_matches('"').trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    if let Some(ffmpeg) = find_ffmpeg() {
        let sibling = ffmpeg.with_file_name(if cfg!(windows) {
            "ffprobe.exe"
        } else {
            "ffprobe"
        });
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    find_on_path(if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    })
}

fn local_ffmpeg_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    Some(
        base.join("LAFLIX")
            .join("ffmpeg")
            .join("bin")
            .join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            }),
    )
}

fn find_on_path(executable: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(executable);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn resolve_ffmpeg() -> Option<PathBuf> {
    find_ffmpeg()
}

#[cfg(windows)]
pub(crate) fn no_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn no_console_window(_command: &mut Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires FFmpeg and a working audio device; set LAFLIX_FFMPEG_PATH"]
    fn plays_generated_mp4() {
        let ffmpeg = find_ffmpeg().expect("ffmpeg for test");
        let dir = std::env::temp_dir().join(format!("laflix-player-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("sample.mp4");
        let status = Command::new(&ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=640x360:rate=30:duration=3",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=3",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&file)
            .status()
            .expect("spawn ffmpeg");
        assert!(status.success(), "fixture generation failed");

        let mut player = NativePlayer::new(file.to_string_lossy(), "Test Pattern");
        player.start(0.0, 0.0).expect("start playback");
        let started = Instant::now();
        let mut frames = 0usize;
        let mut saw_texture = false;
        while started.elapsed() < Duration::from_secs(6) {
            player.refresh();
            if let Some(frame) = player.take_frame() {
                assert_eq!(frame.width, VIDEO_WIDTH);
                assert_eq!(frame.height, VIDEO_HEIGHT);
                assert_eq!(frame.rgba.len(), VIDEO_WIDTH * VIDEO_HEIGHT * 4);
                frames += 1;
                saw_texture = true;
            }
            if player.state() == &PlaybackState::Ended && frames > 0 {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(saw_texture, "no frames decoded; state {:?}", player.state());
        assert!(frames >= 30, "expected about 30fps, got {frames} frames");
        assert_eq!(
            player.state(),
            &PlaybackState::Ended,
            "state {:?}",
            player.state()
        );
        let duration = player.duration().unwrap_or(0.0);
        assert!((duration - 3.0).abs() < 0.5, "duration {duration}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
