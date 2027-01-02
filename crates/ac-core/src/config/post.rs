//! `[post]` and `[render]`: what becomes of a recording afterwards.

use super::*;

/// What a series sets of `[post]` for itself, in `templates/<slug>/post.toml`: which steps
/// run and which models run them.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SeriesPost {
    pub use_vod: Option<bool>,
    pub clean: Option<bool>,
    pub correct: Option<bool>,
    pub emotion: Option<bool>,
    pub voice: Option<bool>,
    pub frames: Option<bool>,
    pub ocr: Option<bool>,
    pub transcriber: Option<Transcriber>,
    pub groq_text_model: Option<String>,
    /// The language its episodes are spoken in and the model that hears them; an episode
    /// with its own in `session.toml` keeps that.
    pub language: Option<String>,
    pub whisper_model: Option<String>,
    /// What the editor starts a new edit of this series with: the pause rule, the loudness
    /// and whether Claude makes the first edit.
    pub pause_max_s: Option<f64>,
    pub pause_speed: Option<f64>,
    pub loudness: Option<f64>,
    pub first_edit: Option<bool>,
    /// Words its episodes are likely to have, for the transcriber.
    pub words: Option<Vec<String>>,
    /// See [`Post::reading`].
    pub reading: Option<f64>,
    /// See [`Post::sound_words`].
    pub sound_words: Option<String>,
    /// The colour it has in the desktop app: `sky`, `rose`, `moss` or `marigold`.
    pub colour: Option<String>,
}

impl SeriesPost {
    /// Writes keys of a series' file (as [`SeriesPost::of`] names it), making it if needed.
    pub fn save<'a>(
        path: &Path,
        values: impl IntoIterator<Item = (&'a str, Option<Value>)>,
    ) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(Error::io(dir))?;
        }
        write_values::<Self>(path, values)
    }

    /// The file for a session of `session_series` (`session.toml`'s `series`) and what it
    /// says; no file switches nothing.
    pub fn of(
        home: &crate::Home,
        config: &Config,
        session_series: &str,
    ) -> Result<(PathBuf, Self)> {
        let state = crate::state::State::load(&home.state_file())?;
        let path = home
            .path(&config.paths.templates)
            .join(state.series_of(config, session_series).slug)
            .join("post.toml");
        let own = match fs::read_to_string(&path) {
            Ok(text) => parse_toml(&path, &text)?,
            Err(e) if e.kind() == ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(Error::io(&path)(e)),
        };
        Ok((path, own))
    }

    pub fn apply(&self, post: &mut Post) {
        for (own, step) in [
            (self.use_vod, &mut post.use_vod),
            (self.clean, &mut post.clean),
            (self.correct, &mut post.correct),
            (self.emotion, &mut post.emotion),
            (self.voice, &mut post.voice),
            (self.frames, &mut post.frames),
            (self.ocr, &mut post.ocr),
        ] {
            *step = own.unwrap_or(*step);
        }
        for (own, value) in [
            (&self.language, &mut post.language),
            (&self.whisper_model, &mut post.whisper_model),
            (&self.sound_words, &mut post.sound_words),
        ] {
            if let Some(own) = own {
                value.clone_from(own);
            }
        }
        post.transcriber = self.transcriber.unwrap_or(post.transcriber);
        post.reading = self.reading.unwrap_or(post.reading);
        if let Some(model) = &self.groq_text_model {
            post.groq_text_model.clone_from(model);
        }
        if let Some(words) = &self.words {
            post.series_words.clone_from(words);
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Post {
    pub auto_after_finalize: bool,
    pub use_vod: bool,
    pub transcriber: Transcriber,
    pub whisper_model: String,
    pub whisper_compute_type: String,
    pub language: String,
    pub frame_interval_s: u32,
    pub scene_threshold: f64,
    pub phash_max_distance: u32,
    pub frame_width: u32,
    pub silence_db: f64,
    pub silence_min_s: f64,
    pub focus_min_keys_per_10s: u32,
    /// Save frames of the picture (stage `frames`); off, nothing of the screen is kept or
    /// read.
    pub frames: bool,
    pub ocr: bool,
    /// Which OCR reads the frames (`post.ocr`).
    pub ocr_engine: OcrEngine,
    /// Frames GLM-OCR reads at once (one model on the GPU, several in flight).
    pub ocr_parallel: u32,
    /// Words the transcriber should expect (names, tools, jargon), e.g. "Rust", "cargo".
    pub vocabulary: Vec<String>,
    /// The words of the session's series ([`SeriesPost::words`]); not a key of this file.
    #[serde(skip)]
    pub series_words: Vec<String>,
    /// Letters a second of a caption (syllables, in Hindi) from which on it is quick to read;
    /// at a third more it is too quick.
    pub reading: f64,
    /// The language sounds are written down in, `en` or `hi`; empty: the recording's.
    pub sound_words: String,
    /// Let a local model replace misheard words with the stream's terms (stage `correct`).
    pub correct: bool,
    /// The correction model, `owner/repo/file.gguf` on Hugging Face.
    pub correct_model: String,
    /// Look-alike words Whisper was less sure of than this are checked (0 to 1).
    pub correct_below: f64,
    /// Label each transcript sentence with the emotion it expresses, using `correct_model`
    /// (stage `emotion`).
    pub emotion: bool,
    /// Read the tone of voice of each sentence with `voice_model` on the GPU (stage `voice`,
    /// installed by `aftercast setup` into `<home>/tools/voice`).
    pub voice: bool,
    /// The voice emotion model, `owner/repo` on Hugging Face (emotion2vec+).
    pub voice_model: String,
    /// Separate the voice from noise and music first (stage `clean`, GPU, installed by
    /// `aftercast setup` into `<home>/tools/voice`); transcription and pauses use the voice.
    pub clean: bool,
    /// Separation models in `<home>/tools/models/uvr`; several make an ensemble.
    pub clean_models: Vec<String>,
    /// How an ensemble is combined: `uvr_min_spec` keeps the quietest estimate per band.
    pub clean_algorithm: String,
    /// Secret: the Groq API keys, one a line, for `transcriber = "groq"` and
    /// `groq_text_model`. Keys of several accounts are used at once; one that is refused is
    /// dropped and one over its limit rests.
    pub groq_keys: String,
    /// A chat model Groq hosts (like `openai/gpt-oss-120b`) for the stages `correct` and
    /// `emotion`, in place of the local `correct_model`: the transcript's text leaves this
    /// computer. Empty: the local model.
    pub groq_text_model: String,
}

impl Default for Post {
    fn default() -> Self {
        Self {
            auto_after_finalize: false,
            use_vod: false,
            transcriber: Transcriber::Groq,
            whisper_model: "large-v3-turbo".into(),
            whisper_compute_type: "float16".into(),
            language: "auto".into(),
            frame_interval_s: 30,
            scene_threshold: 0.30,
            phash_max_distance: 6,
            frame_width: 1280,
            silence_db: -35.0,
            silence_min_s: 4.0,
            focus_min_keys_per_10s: 3,
            frames: true,
            ocr: false,
            ocr_engine: OcrEngine::GlmOcr,
            ocr_parallel: 4,
            vocabulary: Vec::new(),
            series_words: Vec::new(),
            reading: 15.0,
            sound_words: String::new(),
            correct: false,
            correct_model: "unsloth/Qwen3.5-4B-GGUF/Qwen3.5-4B-Q4_K_M.gguf".into(),
            correct_below: 0.95,
            emotion: false,
            voice: false,
            voice_model: "emotion2vec/emotion2vec_plus_large".into(),
            clean: true,
            clean_models: vec![
                "1_HP-UVR.pth".into(),
                "UVR-MDX-NET-Inst_HQ_3.onnx".into(),
                "htdemucs.yaml".into(),
            ],
            clean_algorithm: "uvr_min_spec".into(),
            groq_keys: "keyring:groq".into(),
            groq_text_model: "openai/gpt-oss-120b".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Transcriber {
    FasterWhisper,
    Whisperx,
    WhisperCpp,
    /// Groq's hosted Whisper: the audio leaves this computer.
    Groq,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Render {
    pub encoder: Encoder,
    pub cq: u32,
    /// Who made it and under which licence, written into every export.
    pub maker: String,
    pub licence: String,
    pub pad_start_ms: u32,
    pub pad_end_ms: u32,
    pub short_max_s: u32,
    pub keys_overlay: KeysOverlay,
    pub captions: Captions,
    /// What the export at hand asks beside these settings.
    #[serde(skip)]
    pub asked: Asked,
}

/// What one export asks of whatever is made on the way to it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Asked {
    /// It is packed once more at the end: nothing is to be lost before that.
    pub fine: bool,
    /// How loud it is wanted where the project does not say.
    pub loudness: Option<f64>,
    /// The frame and the frames a second of a timeline's own picture.
    pub size: Option<[u32; 2]>,
    pub fps: Option<f64>,
}

impl Default for Render {
    fn default() -> Self {
        Self {
            encoder: Encoder::Auto,
            cq: 21,
            maker: String::new(),
            licence: String::new(),
            asked: Asked::default(),
            pad_start_ms: 250,
            pad_end_ms: 400,
            short_max_s: 60,
            keys_overlay: KeysOverlay::Alpha,
            captions: Captions::Srt,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Encoder {
    /// The graphics card where its encoder works, else the processor.
    Auto,
    #[serde(alias = "h264_nvenc")]
    Card,
    #[serde(alias = "libx264")]
    Processor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OcrEngine {
    /// GLM-OCR (0.9B vision model) through llama.cpp on the GPU, installed by `aftercast setup`.
    GlmOcr,
    Tesseract,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeysOverlay {
    Burn,
    Alpha,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Captions {
    Burn,
    Srt,
    None,
}
