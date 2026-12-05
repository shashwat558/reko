//! Microphone capture, speech recognition and voice-activity detection.
//!
//! The cpal stream lives on its own thread (streams aren't Send everywhere)
//! and pushes 16 kHz mono chunks to a worker that owns the recogniser, the
//! voice-activity detector and the script follower. The worker emits:
//!   reko:level     f32 0..1, about 20 times a second
//!   reko:speaking  bool, when speech starts or stops
//!   reko:follow    { word, pos } when the reader moves forward/back
//!   reko:heard     the recogniser's current text (for the live caption)
//!   reko:action    voice commands ("back", "forward", "restart", "end")

use crate::follow::{self, Follower, Token};
use crate::models;
use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{bounded, unbounded, Receiver, RecvTimeoutError, Sender};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const RATE: i32 = 16_000;

#[derive(Serialize, Clone)]
pub struct InputDevice {
    pub id: String,
    pub name: String,
    pub default: bool,
}

pub fn input_devices() -> Vec<InputDevice> {
    let host = cpal::default_host();
    let default_id = host.default_input_device().and_then(|d| d.id().ok()).map(|i| i.to_string());
    let mut out: Vec<InputDevice> = host
        .input_devices()
        .map(|it| {
            it.filter_map(|d| {
                let id = d.id().ok()?.to_string();
                let name = d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| d.to_string());
                Some(InputDevice { default: Some(&id) == default_id.as_ref(), id, name })
            })
            .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|d| !d.default);
    out
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Voice,
    Sound,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct StartOptions {
    pub mode: Mode,
    pub model: String,
    pub device: Option<String>,
    /// Displayed words of the script, as the prompter numbers them.
    pub words: Vec<String>,
    /// Word at the reading line when listening starts.
    pub start_word: usize,
    pub commands: bool,
}

enum Msg {
    SetWord(usize),
    Stop,
}

pub struct Session {
    ctl: Sender<Msg>,
    stop_audio: Sender<()>,
}

impl Session {
    pub fn set_word(&self, word: usize) {
        let _ = self.ctl.send(Msg::SetWord(word));
    }
    pub fn stop(self) {
        let _ = self.stop_audio.send(());
        let _ = self.ctl.send(Msg::Stop);
    }
}

#[derive(Serialize, Clone)]
struct FollowEvent {
    word: usize,
    pos: usize,
}

pub fn start(app: AppHandle, opts: StartOptions) -> Result<Session> {
    // Build the models first so errors reach the caller.
    let recognizer = if opts.mode == Mode::Voice {
        Some(build_recognizer(&opts.model)?)
    } else {
        None
    };
    let vad = build_vad();
    if opts.mode == Mode::Sound && vad.is_none() {
        log::info!("voice-activity model missing; sound mode uses loudness only");
    }

    let (audio_tx, audio_rx) = bounded::<Vec<f32>>(64);
    let (stop_audio_tx, stop_audio_rx) = bounded::<()>(1);
    let (ready_tx, ready_rx) = bounded::<Result<()>>(1);
    let device_id = opts.device.clone();
    std::thread::Builder::new().name("reko-mic".into()).spawn(move || {
        match open_stream(device_id.as_deref(), audio_tx) {
            Ok(stream) => {
                let _ = ready_tx.send(Ok(()));
                let _ = stop_audio_rx.recv();
                drop(stream);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
            }
        }
    })?;
    ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|_| anyhow!("the microphone didn't start"))??;

    let (ctl_tx, ctl_rx) = unbounded::<Msg>();
    let english = models::find(&opts.model).map(|m| m.lang == "en" || m.lang == "multi").unwrap_or(true);
    let tokens: Vec<Token> = follow::script_tokens(&opts.words, english);
    std::thread::Builder::new().name("reko-asr".into()).spawn(move || {
        worker(app, opts, tokens, recognizer, vad, audio_rx, ctl_rx);
    })?;
    Ok(Session { ctl: ctl_tx, stop_audio: stop_audio_tx })
}

fn build_recognizer(model: &str) -> Result<sherpa_onnx::OnlineRecognizer> {
    let dir = models::models_dir().join(model);
    let files = models::asr_files(&dir).context("this language isn't downloaded yet")?;
    let s = |p: &std::path::Path| Some(p.to_string_lossy().into_owned());
    let mut cfg = sherpa_onnx::OnlineRecognizerConfig::default();
    cfg.model_config.transducer.encoder = s(&files.encoder);
    cfg.model_config.transducer.decoder = s(&files.decoder);
    cfg.model_config.transducer.joiner = s(&files.joiner);
    cfg.model_config.tokens = s(&files.tokens);
    cfg.model_config.num_threads = std::thread::available_parallelism().map(|n| (n.get() / 2).clamp(1, 4) as i32).unwrap_or(2);
    cfg.decoding_method = Some("greedy_search".into());
    cfg.enable_endpoint = true;
    cfg.rule1_min_trailing_silence = 1.6;
    cfg.rule2_min_trailing_silence = 0.6;
    cfg.rule3_min_utterance_length = 12.0;
    sherpa_onnx::OnlineRecognizer::create(&cfg).context("couldn't load the speech model")
}

fn build_vad() -> Option<sherpa_onnx::VoiceActivityDetector> {
    let path = models::vad_path();
    if !path.exists() {
        return None;
    }
    let mut cfg = sherpa_onnx::VadModelConfig::default();
    cfg.silero_vad.model = Some(path.to_string_lossy().into_owned());
    cfg.silero_vad.threshold = 0.5;
    cfg.silero_vad.min_silence_duration = 0.35;
    cfg.silero_vad.min_speech_duration = 0.1;
    cfg.silero_vad.window_size = 512;
    cfg.silero_vad.max_speech_duration = 30.0;
    cfg.sample_rate = RATE;
    cfg.num_threads = 1;
    sherpa_onnx::VoiceActivityDetector::create(&cfg, 30.0)
}

fn open_stream(device_id: Option<&str>, tx: Sender<Vec<f32>>) -> Result<cpal::Stream> {
    let host = cpal::default_host();
    let device = device_id
        .and_then(|id| host.input_devices().ok()?.find(|d| d.id().map(|i| i.to_string()).as_deref() == Ok(id)))
        .or_else(|| host.default_input_device())
        .context("no microphone found")?;
    let supported = device.default_input_config().context("the microphone has no usable format")?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    log::info!("microphone: {} · {} Hz · {} ch · {:?}", device, config.sample_rate, config.channels, format);
    let channels = config.channels.max(1) as usize;
    let rate = config.sample_rate as i32;
    let resampler = (rate != RATE).then(|| sherpa_onnx::LinearResampler::create(rate, RATE)).flatten();

    // Downmix to mono, resample to 16 kHz, hand off without blocking the audio thread.
    let emit = move |mono: Vec<f32>| {
        let out = match &resampler {
            Some(r) => r.resample(&mono, false),
            None => mono,
        };
        let _ = tx.try_send(out);
    };
    let err = |e| log::warn!("microphone: {e}");
    macro_rules! build {
        ($t:ty, $conv:expr) => {
            device.build_input_stream::<$t, _, _>(
                config.clone(),
                move |data: &[$t], _| {
                    let mono: Vec<f32> = data.chunks(channels).map(|f| f.iter().map(|&s| $conv(s)).sum::<f32>() / channels as f32).collect();
                    emit(mono);
                },
                err,
                None,
            )
        };
    }
    let stream = match format {
        cpal::SampleFormat::F32 => build!(f32, |s: f32| s),
        cpal::SampleFormat::I16 => build!(i16, |s: i16| s as f32 / 32768.0),
        cpal::SampleFormat::U16 => build!(u16, |s: u16| (s as f32 - 32768.0) / 32768.0),
        cpal::SampleFormat::I32 => build!(i32, |s: i32| s as f32 / 2147483648.0),
        f => return Err(anyhow!("unsupported microphone format {f:?}")),
    }
    .context("couldn't open the microphone")?;
    stream.play().context("couldn't start the microphone")?;
    Ok(stream)
}

fn worker(
    app: AppHandle,
    opts: StartOptions,
    tokens: Vec<Token>,
    recognizer: Option<sherpa_onnx::OnlineRecognizer>,
    vad: Option<sherpa_onnx::VoiceActivityDetector>,
    audio: Receiver<Vec<f32>>,
    ctl: Receiver<Msg>,
) {
    let stream = recognizer.as_ref().map(|r| r.create_stream());
    let mut follower = Follower::new(tokens);
    follower.set_word(opts.start_word);

    let mut level_acc = 0f32;
    let mut level_n = 0usize;
    let mut last_level = Instant::now();
    let mut speaking = false;
    let mut last_text = String::new();
    // Loudness fallback when the VAD model is missing.
    let mut noise_floor = 0.01f32;
    let mut loud_until = Instant::now();

    let _ = app.emit("reko:listening", true);
    loop {
        while let Ok(msg) = ctl.try_recv() {
            match msg {
                Msg::SetWord(w) => follower.set_word(w),
                Msg::Stop => {
                    let _ = app.emit("reko:speaking", false);
                    let _ = app.emit("reko:listening", false);
                    return;
                }
            }
        }
        let chunk = match audio.recv_timeout(Duration::from_millis(100)) {
            Ok(c) => c,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                let _ = app.emit("reko:listening", false);
                let _ = app.emit("reko:voice-error", "The microphone stopped.");
                return;
            }
        };
        if chunk.is_empty() {
            continue;
        }
        if log::log_enabled!(log::Level::Trace) {
            log::trace!("chunk {} samples, queue {}", chunk.len(), audio.len());
        }

        // Level meter.
        let rms = (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt();
        level_acc += rms;
        level_n += 1;
        if last_level.elapsed() >= Duration::from_millis(50) {
            let avg = level_acc / level_n.max(1) as f32;
            // Map roughly -60..-10 dBFS onto 0..1.
            let db = 20.0 * avg.max(1e-6).log10();
            let _ = app.emit("reko:level", ((db + 60.0) / 50.0).clamp(0.0, 1.0));
            level_acc = 0.0;
            level_n = 0;
            last_level = Instant::now();
        }

        // Speaking or not.
        let now_speaking = if let Some(v) = &vad {
            v.accept_waveform(&chunk);
            while !v.is_empty() {
                v.pop();
            }
            v.detected()
        } else {
            if rms < noise_floor * 2.0 {
                noise_floor = noise_floor * 0.995 + rms * 0.005;
            }
            if rms > (noise_floor * 3.5).max(0.012) {
                loud_until = Instant::now() + Duration::from_millis(350);
            }
            Instant::now() < loud_until
        };
        if now_speaking != speaking {
            speaking = now_speaking;
            let _ = app.emit("reko:speaking", speaking);
        }

        // Recognition and following.
        if let (Some(rec), Some(st)) = (&recognizer, &stream) {
            st.accept_waveform(RATE, &chunk);
            while rec.is_ready(st) {
                rec.decode(st);
            }
            let text = rec.get_result(st).map(|r| r.text).unwrap_or_default();
            if text != last_text {
                last_text = text.clone();
                log::debug!("heard: {text}");
                let _ = app.emit("reko:heard", &text);
                if let Some(p) = follower.update(&text) {
                    let _ = app.emit("reko:follow", FollowEvent { word: p.word, pos: p.pos });
                }
            }
            if rec.is_endpoint(st) {
                if opts.commands {
                    if let Some(cmd) = follow::command(&text) {
                        let _ = app.emit_to(crate::prompter::LABEL, "reko:action", cmd);
                    }
                }
                rec.reset(st);
                follower.new_utterance();
                last_text.clear();
            }
        }
    }
}

/// Run a WAV file through a model and the follower: used by `reko --voice-test`.
pub fn file_test(model: &str, wav: &str, script: Option<&str>) -> Result<()> {
    let rec = build_recognizer(model)?;
    let w = sherpa_onnx::Wave::read(wav).context("reading wav")?;
    let st = rec.create_stream();
    let words: Vec<String> = script.map(|s| s.split_whitespace().map(String::from).collect()).unwrap_or_default();
    let mut follower = Follower::new(follow::script_tokens(&words, true));
    let samples = w.samples();
    let step = (w.sample_rate() / 10) as usize; // 100 ms chunks, like a live mic
    let t0 = Instant::now();
    let mut last = String::new();
    let mut fed = 0usize;
    for chunk in samples.chunks(step.max(1)) {
        fed += chunk.len();
        st.accept_waveform(w.sample_rate(), chunk);
        while rec.is_ready(&st) {
            rec.decode(&st);
        }
        let text = rec.get_result(&st).map(|r| r.text).unwrap_or_default();
        if text != last {
            last = text.clone();
            let p = follower.update(&text);
            println!("{:>6} heard: {text:<60} {}", format!("@{:.1}s", fed as f32 / w.sample_rate() as f32), p.map(|p| format!("→ word {}", p.word)).unwrap_or_default());
        }
        if rec.is_endpoint(&st) {
            rec.reset(&st);
            follower.new_utterance();
            last.clear();
        }
    }
    st.input_finished();
    while rec.is_ready(&st) {
        rec.decode(&st);
    }
    println!("final: {}", rec.get_result(&st).map(|r| r.text).unwrap_or_default());
    println!("audio {:.1}s processed in {:.2}s", samples.len() as f32 / w.sample_rate() as f32, t0.elapsed().as_secs_f32());
    Ok(())
}

/// Print microphone chunk timing for a few seconds: `reko --mic-test`.
pub fn mic_test() -> Result<()> {
    let (tx, rx) = bounded::<Vec<f32>>(64);
    let _stream = open_stream(None, tx)?;
    let t0 = Instant::now();
    let mut n = 0;
    while t0.elapsed() < Duration::from_secs(3) {
        if let Ok(c) = rx.recv_timeout(Duration::from_millis(500)) {
            n += c.len();
            println!("{:>6.3}s chunk {:>5} samples (16 kHz total {:.2}s)", t0.elapsed().as_secs_f32(), c.len(), n as f32 / RATE as f32);
        }
    }
    Ok(())
}
