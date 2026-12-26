//! Turning recordings into text, one after the other, while the window stays usable.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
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
    /// The model is loaded. `graphics`: the card it runs on; none for the processor.
    #[cfg(not(target_os = "macos"))]
    Loaded { graphics: Option<&'a str> },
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
    /// Use the graphics card if possible. Means nothing on a Mac.
    graphics: bool,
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
    graphics: bool,
    again: bool,
) -> Result<(), String> {
    let model = models::find(&model).ok_or("unknown model")?;
    let mut line = converter.lock();
    if line.running && converter.stopped() {
        return Err("the last run is still stopping".into());
    }
    let jobs = ids.into_iter().map(|id| Job { id, model, language: language.clone(), graphics, again });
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
    drop(Mark(Mark::file(&app))); // this is no crash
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

/// How many seconds of sound one second is enough for, with the smallest model.
#[derive(Serialize)]
pub struct Speeds {
    /// Of the processor; on a Mac of everything together.
    speed: f64,
    /// Of the graphics card. None if there is no choice, 0 if it did not work.
    graphics: Option<f64>,
    /// Its name.
    card: Option<String>,
}

/// Converts the trial recording with the smallest model, which is downloaded if necessary.
/// `convert_stop` stops it.
#[tauri::command(async)]
pub fn trial(app: AppHandle, converter: State<Converter>) -> Result<Speeds, Failure> {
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

fn measure(app: &AppHandle) -> Result<Speeds, Error> {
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
    let sound = dir.join("trial.mp3");
    std::fs::write(&sound, TRIAL_SOUND).map_err(|e| other(&e))?;
    let resources = app.path().resource_dir().ok();
    let (speed, _) = time(&sound, resources.as_deref(), false, &|| converter.stopped())?;
    let (graphics, card) = if cfg!(target_os = "macos") { (None, None) } else { try_graphics(&converter, &sound)? };
    Ok(Speeds { speed, graphics, card })
}

/// The speed, and the graphics card if one was used.
fn time(
    sound: &Path,
    resources: Option<&Path>,
    graphics: bool,
    stopped: &dyn Fn() -> bool,
) -> Result<(f64, Option<String>), Error> {
    let samples = audio::speech(sound).map_err(|e| Error::Other(e.to_string()))?;
    let engine = batch_stt_whisper::load(&TRIAL, resources, graphics)?;
    let run = || {
        let start = Instant::now();
        let result = engine.transcribe(&samples, Some("de"), &mut |_| !stopped())?;
        if result["text"].as_str().is_none_or(|t| t.len() < 100) {
            return Err(Error::Other("no text came out".into()));
        }
        Ok(start.elapsed())
    };
    let mut took = run()?;
    // The first time includes preparations, which matter only on fast computers. With a graphics
    // card they can take long everywhere.
    if graphics || took < Duration::from_secs(10) {
        took = took.min(run()?);
    }
    let speed = samples.len() as f64 / audio::SPEECH_RATE as f64 / took.as_secs_f64().max(0.001);
    Ok((speed, engine.graphics().map(str::to_owned)))
}

/// Makes this program measure the graphics card and end, see `try_graphics`.
pub const MEASURE: &str = "--measure-graphics";
/// If it takes longer than this, something hangs, or it is of no use.
const PATIENCE: Duration = Duration::from_secs(240);

/// Measures the graphics card in a program of its own: a bad driver can crash or hang it, and this
/// one goes on.
fn try_graphics(converter: &Converter, sound: &Path) -> Result<(Option<f64>, Option<String>), Error> {
    use std::process::{Command, Stdio};
    let failed = Ok((Some(0.0), None));
    let Ok(program) = std::env::current_exe() else { return failed };
    let mut command = Command::new(program);
    command.arg(MEASURE).arg(sound).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else { return failed };
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if converter.stopped() || start.elapsed() > PATIENCE => {
                let _ = child.kill();
                let _ = child.wait();
                return if converter.stopped() { Err(Error::Cancelled) } else { failed };
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return failed,
        }
    };
    // Two short lines, which fit into the pipe.
    let answer = child.stdout.take().and_then(|out| std::io::read_to_string(out).ok()).unwrap_or_default();
    let mut lines = answer.lines();
    match (status.success(), lines.next().and_then(|l| l.parse().ok()), lines.next()) {
        (true, Some(speed), Some(card)) => Ok((Some(speed), Some(card.to_owned()))),
        // It works, but without a graphics card.
        (true, Some(_), None) => Ok((None, None)),
        _ => failed,
    }
}

/// The other side of `try_graphics`. Returns the exit code.
pub fn measure_graphics(sound: &Path) -> i32 {
    match time(sound, None, true, &|| false) {
        Ok((speed, card)) => {
            println!("{speed}");
            if let Some(card) = card {
                println!("{card}");
            }
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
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
    let mut engine: Option<((&'static str, bool), Box<dyn Engine>)> = None;
    let mut mark = None;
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
        let wanted = (job.model.id, job.graphics);
        if engine.as_ref().is_none_or(|(loaded, _)| *loaded != wanted) {
            // Two models at once might not fit into memory.
            engine = None;
            mark = None; // before the next one, which is the same file
            if job.model.dir().is_none() {
                fetch(app, &converter, job.model)?;
            }
        }
        send(app, Event::Begin { id });
        let engine = match &mut engine {
            Some((_, engine)) => engine,
            none => {
                let resources = app.path().resource_dir().ok();
                mark = job.graphics.then(|| Mark::set(app));
                let loaded = batch_stt_whisper::load(job.model, resources.as_deref(), job.graphics)?;
                if loaded.graphics().is_none() {
                    mark = None;
                }
                #[cfg(not(target_os = "macos"))]
                send(app, Event::Loaded { graphics: loaded.graphics() });
                &mut none.insert((wanted, loaded)).1
            }
        };
        match convert(app, &converter, engine.as_ref(), &job) {
            Ok(item) => send(app, Event::Done { id, item: &item }),
            Err((name, _)) if name == "cancelled" => return Err(Error::Cancelled),
            Err((name, message)) => send(app, Event::Failed { id, name, message }),
        }
    }
    drop(engine);
    drop(mark);
    if converter.stopped() { Err(Error::Cancelled) } else { Ok(()) }
}

/// A file that is there while the graphics card works. If the program finds it when it starts, the
/// last one crashed, most likely because of the driver.
struct Mark(Option<PathBuf>);

impl Mark {
    fn file(app: &AppHandle) -> Option<PathBuf> {
        // A Mac has no choice, see `batch_stt_whisper::load`.
        if cfg!(target_os = "macos") { None } else { Some(app.path().app_config_dir().ok()?.join("graphics")) }
    }

    fn set(app: &AppHandle) -> Self {
        let file = Self::file(app);
        if let Some(file) = &file {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, "");
        }
        Self(file)
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        if let Some(file) = &self.0 {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// Whether the program crashed the last time while the graphics card was working. Says so once.
#[tauri::command(async)]
pub fn graphics_crashed(app: AppHandle, converter: State<Converter>) -> bool {
    !converter.running() && Mark::file(&app).is_some_and(|f| std::fs::remove_file(f).is_ok())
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
