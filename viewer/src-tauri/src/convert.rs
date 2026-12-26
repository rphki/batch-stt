//! Turning recordings into text, one after the other, while the window stays usable.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use batch_stt_archive::audio;
use batch_stt_archive::library::Item;
use batch_stt_whisper::hardware::{self, Hardware};
use batch_stt_whisper::models::{self, MODELS, TRIAL};
use batch_stt_whisper::{Engine, Error, Model};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::Archive;

/// The window hears about everything under this name.
const EVENT: &str = "convert";
/// Under this name it hears how much of the trial model has arrived, from 0 to 1.
const TRIAL_EVENT: &str = "trial";
/// One minute of speech in the public domain, see trial/README.md.
const TRIAL_SOUND: &[u8] = include_bytes!("../trial/kafka.mp3");
/// Shortest time between two messages about a download.
const PAUSE: Duration = Duration::from_millis(200);

#[derive(Serialize)]
pub struct ModelState {
    #[serde(flatten)]
    model: &'static Model,
    /// It is on this computer.
    here: bool,
}

/// The models to choose from.
#[tauri::command(async)]
pub fn convert_models() -> Vec<ModelState> {
    MODELS.iter().map(|model| ModelState { model, here: model.dir().is_some() }).collect()
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Event<'a> {
    /// A model is being downloaded, `done` bytes so far.
    Download { model: &'a str, done: u64 },
    /// The recording is being read and the model loaded.
    Begin { id: &'a str },
    Progress { id: &'a str, done: f64, text: &'a str },
    Done { id: &'a str, item: &'a Item },
    /// Somebody else had converted it before its turn came.
    Skipped { id: &'a str },
    Failed { id: &'a str, name: &'a str, message: String },
    /// Nothing is running any more. `name` and `message`: why, if it did not simply finish.
    End { name: Option<&'a str>, message: String },
}

#[derive(Clone)]
struct Job {
    id: String,
    model: &'static Model,
    language: Option<String>,
    /// Convert it even if there is a text already.
    again: bool,
}

#[derive(Default)]
struct Line {
    jobs: VecDeque<Job>,
    running: bool,
    /// The trial is running, and `running` is set so that nothing else starts.
    trial: bool,
}

#[derive(Default)]
pub struct Converter {
    line: Mutex<Line>,
    stop: AtomicBool,
}

impl Converter {
    fn lock(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Something is being done that would be lost. The trial does not count.
    pub fn running(&self) -> bool {
        let line = self.lock();
        line.running && !line.trial
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// The next job. Without one, this run is over.
    fn next(&self) -> Option<Job> {
        let mut line = self.lock();
        if self.stopped() {
            line.jobs.clear();
        }
        let job = line.jobs.pop_front();
        line.running = job.is_some();
        job
    }
}

/// Puts recordings into the line and starts working if nothing is running.
#[tauri::command(async)]
pub fn convert_start(
    app: AppHandle,
    converter: State<Converter>,
    ids: Vec<String>,
    model: String,
    language: Option<String>,
    again: bool,
) -> Result<(), String> {
    let model = models::find(&model).ok_or("unknown model")?;
    let mut line = converter.lock();
    if line.running && converter.stopped() {
        return Err("the last run is still stopping".into());
    }
    let jobs = ids.into_iter().map(|id| Job { id, model, language: language.clone(), again });
    line.jobs.extend(jobs);
    if !line.running && !line.jobs.is_empty() {
        line.running = true;
        converter.stop.store(false, Ordering::Relaxed);
        // MLX wants one thread for everything it does with a model.
        std::thread::spawn(move || work(&app));
    }
    Ok(())
}

/// Stops after the current stretch of the recording. What is finished stays.
#[tauri::command]
pub fn convert_stop(converter: State<Converter>) {
    converter.stop.store(true, Ordering::Relaxed);
}

/// Closes the program although a conversion is running.
#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}

#[tauri::command(async)]
pub fn hardware() -> Hardware {
    hardware::look()
}

#[derive(Serialize)]
pub struct Failure {
    name: &'static str,
    message: String,
}

/// Converts the trial recording with the smallest model, which is downloaded if necessary.
/// Returns how many seconds of sound one second is enough for. `convert_stop` stops it.
#[tauri::command(async)]
pub fn trial(app: AppHandle, converter: State<Converter>) -> Result<f64, Failure> {
    {
        let mut line = converter.lock();
        if line.running {
            return Err(Failure { name: "busy", message: "a conversion is running".into() });
        }
        (line.running, line.trial) = (true, true);
        converter.stop.store(false, Ordering::Relaxed);
    }
    let own = app.clone();
    // MLX wants one thread for everything it does with a model.
    let result = std::thread::spawn(move || measure(&own)).join();
    let result = result.unwrap_or_else(|_| Err(Error::Other("internal error".into())));
    let mut line = converter.lock();
    line.trial = false;
    // Recordings that were put into the line meanwhile.
    line.running = !line.jobs.is_empty();
    if line.running {
        converter.stop.store(false, Ordering::Relaxed);
        std::thread::spawn(move || work(&app));
    }
    result.map_err(|e| Failure { name: name(&e), message: e.to_string() })
}

fn measure(app: &AppHandle) -> Result<f64, Error> {
    let converter = app.state::<Converter>();
    let other = |e: &dyn std::fmt::Display| Error::Other(e.to_string());
    if TRIAL.dir().is_none() {
        let mut last: Option<Instant> = None;
        TRIAL.fetch(&mut |done| {
            if last.is_none_or(|t| t.elapsed() > PAUSE) {
                last = Some(Instant::now());
                let _ = app.emit(TRIAL_EVENT, done as f64 / TRIAL.size as f64);
            }
            !converter.stopped()
        })?;
    }
    let _ = app.emit(TRIAL_EVENT, 1.0);
    let dir = crate::cache_dir(app).map_err(|e| other(&e))?;
    std::fs::create_dir_all(&dir).map_err(|e| other(&e))?;
    let file = dir.join("trial.mp3");
    std::fs::write(&file, TRIAL_SOUND).map_err(|e| other(&e))?;
    let samples = audio::speech(&file).map_err(|e| other(&e))?;
    let resources = app.path().resource_dir().ok();
    let engine = batch_stt_whisper::load(&TRIAL, resources.as_deref())?;
    let run = || {
        let start = Instant::now();
        let result = engine.transcribe(&samples, Some("de"), &mut |_| !converter.stopped())?;
        if result["text"].as_str().is_none_or(|t| t.len() < 100) {
            return Err(Error::Other("no text came out".into()));
        }
        Ok(start.elapsed())
    };
    let mut took = run()?;
    // The first time includes preparations, which matter only on fast computers.
    if took < Duration::from_secs(10) {
        took = took.min(run()?);
    }
    Ok(samples.len() as f64 / audio::SPEECH_RATE as f64 / took.as_secs_f64().max(0.001))
}

fn send(app: &AppHandle, event: Event) {
    // Without a window nobody needs to know.
    let _ = app.emit(EVENT, event);
}

fn name(e: &Error) -> &'static str {
    match e {
        Error::Cancelled => "cancelled",
        Error::Loop => "loop",
        Error::NoModel => "noSpeechModel",
        Error::Download(_) => "download",
        Error::Unsupported => "unsupported",
        Error::Other(_) => "other",
    }
}

fn work(app: &AppHandle) {
    let run = std::panic::AssertUnwindSafe(|| run(app));
    let result = std::panic::catch_unwind(run).unwrap_or_else(|_| Err(Error::Other("internal error".into())));
    let (name, message) = match &result {
        Ok(()) => (None, String::new()),
        Err(e) => (Some(name(e)), e.to_string()),
    };
    if result.is_err() {
        let converter = app.state::<Converter>();
        *converter.lock() = Line::default();
    }
    send(app, Event::End { name, message });
}

/// Works until the line is empty. An error here ends the run; trouble with one recording does not.
fn run(app: &AppHandle) -> Result<(), Error> {
    let converter = app.state::<Converter>();
    let _awake = Awake::new();
    let mut engine: Option<(&'static str, Box<dyn Engine>)> = None;
    while let Some(job) = converter.next() {
        let id = job.id.as_str();
        let found = app.state::<Archive>().lock().item(id).map(|i| !job.again && (i.ready || i.has_text));
        match found {
            Ok(false) => {}
            // Taken off the list, or done in the meantime.
            _ => {
                send(app, Event::Skipped { id });
                continue;
            }
        }
        if engine.as_ref().is_none_or(|(loaded, _)| *loaded != job.model.id) {
            // Two models at once might not fit into memory.
            engine = None;
            if job.model.dir().is_none() {
                fetch(app, &converter, job.model)?;
            }
        }
        send(app, Event::Begin { id });
        let engine = match &mut engine {
            Some((_, engine)) => engine,
            none => {
                let resources = app.path().resource_dir().ok();
                &mut none.insert((job.model.id, batch_stt_whisper::load(job.model, resources.as_deref())?)).1
            }
        };
        match convert(app, &converter, engine.as_ref(), &job) {
            Ok(item) => send(app, Event::Done { id, item: &item }),
            Err((name, _)) if name == "cancelled" => return Err(Error::Cancelled),
            Err((name, message)) => send(app, Event::Failed { id, name, message }),
        }
    }
    if converter.stopped() { Err(Error::Cancelled) } else { Ok(()) }
}

fn fetch(app: &AppHandle, converter: &Converter, model: &Model) -> Result<(), Error> {
    let mut last: Option<Instant> = None;
    model.fetch(&mut |done| {
        if last.is_none_or(|t| t.elapsed() > PAUSE) {
            last = Some(Instant::now());
            send(app, Event::Download { model: model.id, done });
        }
        !converter.stopped()
    })
}

/// Fails with a name for the window and a message.
fn convert(
    app: &AppHandle,
    converter: &Converter,
    engine: &dyn Engine,
    job: &Job,
) -> Result<Item, (&'static str, String)> {
    let archive = app.state::<Archive>();
    let id = job.id.as_str();
    let unreadable = |e: batch_stt_archive::Error| match e {
        batch_stt_archive::Error::Unreadable(_) => ("format", e.to_string()),
        e => ("other", e.to_string()),
    };
    let path = archive.lock().audio(id).map_err(unreadable)?.to_path_buf();
    let samples = audio::speech(&path).map_err(unreadable)?;
    let result = engine.transcribe(&samples, job.language.as_deref(), &mut |p| {
        send(app, Event::Progress { id, done: p.done, text: p.text });
        !converter.stopped()
    });
    let result = result.map_err(|e| (name(&e), e.to_string()))?;
    let saved = archive.lock().save_transcript(id, &result);
    saved.map_err(unreadable)
}

/// Keeps the computer from falling asleep; the display may turn off.
/// Has to be dropped on the thread that made it, for Windows.
struct Awake(#[cfg(unix)] Option<std::process::Child>);

impl Awake {
    /// A program that ends by itself if this one does.
    #[cfg(unix)]
    fn new() -> Self {
        use std::process::{Command, Stdio};
        let own = std::process::id().to_string();
        #[cfg(target_os = "macos")]
        let child = Command::new("/usr/bin/caffeinate").args(["-i", "-w", &own]).stdout(Stdio::null()).spawn();
        #[cfg(not(target_os = "macos"))]
        let child = Command::new("systemd-inhibit")
            .args(["--what=idle:sleep", "--who=BatchSTT", "--why=Transcribing", "tail", "-f", "/dev/null", "--pid", &own])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        Self(child.ok())
    }

    #[cfg(windows)]
    fn new() -> Self {
        use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
        // SAFETY: only takes flags.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Self()
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Power::{ES_CONTINUOUS, SetThreadExecutionState};
            // SAFETY: as above.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        }
    }
}
