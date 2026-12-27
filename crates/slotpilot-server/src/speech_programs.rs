//! The speech engines that are programs on the service's computer, run as
//! child processes for one text each, never through a shell: Piper
//! ([`Piper`]) and eSpeak NG ([`EspeakNg`]).

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use slotpilot_store::speech_entries::is_speech_language;

use crate::pronunciation::pronounced;
use crate::speech_engine::{Engine, SpeechEngine, Stop, Utterance, Voice};

/// The id of the eSpeak NG voice, which speaks every language.
pub const ESPEAK_VOICE: &str = "espeak-ng";

/// One run of an engine: the program, its arguments, the text it reads
/// from standard input and the WAV file it writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub stdin: String,
    pub output: PathBuf,
}

/// Runs engine programs; replaced in tests.
pub trait Runner: Send + Sync {
    /// Runs `job` to its end, or until `stop` is set: then the program is
    /// ended with the programs it started, which is an error. Returns only
    /// once the program is gone.
    fn run(&self, job: &Job, stop: &Stop) -> io::Result<()>;
}

/// Runs the program as a child process, without a shell. It is stopped with
/// all it started, as it may be a script that starts the engine; on Windows
/// only the program itself is.
pub struct ProcessRunner;

/// Has the programs `command` starts end with it ([`end`]).
fn with_its_own_group(command: &mut Command) -> &mut Command {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    command
}

/// Ends a `child` not waited for yet, and on Unix its process group.
fn end(child: &mut Child) {
    // Not waited for, the child keeps its number, which is also that of its
    // group, so no other can have it.
    #[cfg(unix)]
    if let Some(group) = i32::try_from(child.id())
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
}

impl Runner for ProcessRunner {
    fn run(&self, job: &Job, stop: &Stop) -> io::Result<()> {
        let mut command = Command::new(&job.program);
        command
            .args(&job.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = with_its_own_group(&mut command).spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            // A program that exits early closes the pipe; its exit status
            // tells what went wrong.
            let _ = stdin.write_all(job.stdin.as_bytes());
            let _ = stdin.write_all(b"\n");
        }
        let error = loop {
            // Looked at before the program, so one that is done counts.
            let stopped = stop.is_set();
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => {
                    return Err(io::Error::other(format!(
                        "{} ended with {status}",
                        job.program.display()
                    )));
                }
                Ok(None) if stopped => {
                    break io::Error::new(
                        io::ErrorKind::Interrupted,
                        format!("{} was stopped", job.program.display()),
                    );
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(error) => break error,
            }
        };
        // Waiting for its end leaves no zombie, and closes the output file,
        // which Windows would not let go before.
        end(&mut child);
        let _ = child.wait();
        Err(error)
    }
}

/// The file of program `name` in one of the folders of `path` (a `PATH`
/// value), if any.
pub fn find_program(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    let file_name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    std::env::split_paths(path?)
        .map(|folder| folder.join(&file_name))
        .find(|candidate| candidate.is_file())
}

/// A program named by the environment variable `variable`, else found in
/// the `PATH`.
pub fn locate(variable: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(variable).filter(|value| !value.is_empty()) {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
        tracing::warn!("{variable} names {}, which is not a file", path.display());
        return None;
    }
    find_program(name, std::env::var_os("PATH").as_deref()).or_else(|| {
        let folders = fallback_folders(
            std::env::consts::OS,
            std::env::var_os("ProgramFiles").map(PathBuf::from),
        );
        find_program(name, std::env::join_paths(folders).ok().as_deref())
    })
}

/// Where installers put the programs when the `PATH` of the service does
/// not name them: the eSpeak NG installer on Windows, Homebrew on macOS
/// (a service started outside a terminal gets a short `PATH`).
/// `program_files` is the Windows `ProgramFiles` folder.
fn fallback_folders(os: &str, program_files: Option<PathBuf>) -> Vec<PathBuf> {
    match os {
        "windows" => program_files
            .map(|folder| vec![folder.join("eSpeak NG")])
            .unwrap_or_default(),
        "macos" => vec!["/opt/homebrew/bin".into(), "/usr/local/bin".into()],
        _ => Vec::new(),
    }
}

/// Gives the words Piper pronounces otherwise, by language, as they are set
/// now.
pub type Pronunciations = Box<dyn Fn() -> BTreeMap<String, BTreeMap<String, String>> + Send + Sync>;

/// Piper: a voice is a model `<name>.onnx` with its `<name>.onnx.json` in
/// `<voices_dir>/<language>/`.
pub struct Piper {
    pub program: Option<PathBuf>,
    pub voices_dir: PathBuf,
    /// The words it reads wrong, once they are known.
    pub pronunciations: Arc<OnceLock<Pronunciations>>,
    pub runner: Arc<dyn Runner>,
}

impl SpeechEngine for Piper {
    fn engine(&self) -> Engine {
        Engine::Piper
    }

    fn ready(&self) -> bool {
        self.program.is_some()
    }

    /// Read anew each time, so a voice added to the folder is found without
    /// a restart.
    fn voices(&self) -> Vec<Voice> {
        if self.ready() {
            piper_voices(&self.voices_dir)
        } else {
            Vec::new()
        }
    }

    fn utterance(&self, voice: &Voice, language: &str, text: &str) -> Option<Utterance> {
        let program = self.program.clone()?;
        let model = voice.model.clone()?;
        let runner = self.runner.clone();
        let words = self.pronunciations.get().map(|source| source());
        let written = match words.as_ref().and_then(|words| words.get(language)) {
            Some(words) => pronounced(text, words),
            None => text.to_owned(),
        };
        let stdin = written.clone();
        Some(Utterance::new(written, move |output, stop| {
            let job = Job {
                program: program.clone(),
                args: vec![
                    "--model".into(),
                    model.clone().into(),
                    "--output_file".into(),
                    output.into(),
                ],
                stdin: stdin.clone(),
                output: output.to_owned(),
            };
            runner.run(&job, stop)
        }))
    }

    fn describe(&self) -> String {
        match &self.program {
            Some(path) => format!("Piper ({}, {} voices)", path.display(), self.voices().len()),
            None => "no Piper".to_owned(),
        }
    }
}

/// eSpeak NG, whose only voice speaks every language.
pub struct EspeakNg {
    pub program: Option<PathBuf>,
    pub runner: Arc<dyn Runner>,
}

impl SpeechEngine for EspeakNg {
    fn engine(&self) -> Engine {
        Engine::EspeakNg
    }

    fn ready(&self) -> bool {
        self.program.is_some()
    }

    fn voices(&self) -> Vec<Voice> {
        let voice = Voice {
            id: ESPEAK_VOICE.to_owned(),
            language: None,
            engine: Engine::EspeakNg,
            model: None,
        };
        self.ready().then_some(voice).into_iter().collect()
    }

    fn utterance(&self, _voice: &Voice, language: &str, text: &str) -> Option<Utterance> {
        let program = self.program.clone()?;
        let runner = self.runner.clone();
        let (language, stdin) = (language.to_owned(), text.to_owned());
        Some(Utterance::new(text.to_owned(), move |output, stop| {
            let job = Job {
                program: program.clone(),
                args: vec![
                    "-v".into(),
                    language.clone().into(),
                    "-w".into(),
                    output.into(),
                    "--stdin".into(),
                ],
                stdin: stdin.clone(),
                output: output.to_owned(),
            };
            runner.run(&job, stop)
        }))
    }

    fn describe(&self) -> String {
        match &self.program {
            Some(path) => format!("eSpeak NG ({})", path.display()),
            None => "no eSpeak NG".to_owned(),
        }
    }
}

/// The Piper voices in `voices_dir`: `<language>/<name>.onnx` files that
/// have their `<name>.onnx.json`, sorted by language and name.
pub(crate) fn piper_voices(voices_dir: &Path) -> Vec<Voice> {
    let sorted_entries = |dir: &Path| -> Vec<PathBuf> {
        let mut paths: Vec<_> = fs::read_dir(dir)
            .map(|entries| entries.filter_map(Result::ok).map(|e| e.path()).collect())
            .unwrap_or_default();
        paths.sort();
        paths
    };
    let mut voices = Vec::new();
    for language_dir in sorted_entries(voices_dir) {
        let Some(language) = language_dir.file_name().and_then(OsStr::to_str) else {
            continue;
        };
        if !is_speech_language(language) || !language_dir.is_dir() {
            continue;
        }
        for model in sorted_entries(&language_dir) {
            let Some(name) = model.file_name().and_then(OsStr::to_str) else {
                continue;
            };
            let Some(id) = name.strip_suffix(".onnx") else {
                continue;
            };
            let config = language_dir.join(format!("{name}.json"));
            if id.is_empty() || !model.is_file() || !config.is_file() {
                continue;
            }
            voices.push(Voice {
                id: id.to_owned(),
                language: Some(language.to_owned()),
                engine: Engine::Piper,
                model: Some(model.clone()),
            });
        }
    }
    voices
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    use crate::speech::tests::until;
    use crate::speech::tests::{add_voice, speech};

    #[test]
    fn programs_are_found_in_the_path() {
        let folder = tempfile::tempdir().unwrap();
        let bin = folder.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let name = if cfg!(windows) { "piper.exe" } else { "piper" };
        fs::write(bin.join(name), "").unwrap();
        let path = std::env::join_paths([folder.path().join("empty"), bin.clone()]).unwrap();
        assert_eq!(find_program("piper", Some(&path)), Some(bin.join(name)));
        assert_eq!(find_program("espeak-ng", Some(&path)), None);
        assert_eq!(find_program("piper", None), None);
    }

    #[test]
    fn installers_folders_are_searched_where_the_path_may_miss_them() {
        assert_eq!(
            fallback_folders("windows", Some(PathBuf::from(r"C:\Program Files"))),
            [PathBuf::from(r"C:\Program Files").join("eSpeak NG")]
        );
        assert!(fallback_folders("windows", None).is_empty());
        assert_eq!(
            fallback_folders("macos", None),
            [
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/usr/local/bin")
            ]
        );
        assert!(fallback_folders("linux", None).is_empty());
    }

    #[test]
    fn programs_get_the_voice_and_the_output_file_and_read_the_text() {
        let (speech, jobs, folder) = speech(true, true);
        add_voice(folder.path(), "de", "de_DE-a");
        speech.synthesize("de", None, "Start!").unwrap();
        speech.synthesize("en", None, "-v x").unwrap();
        let jobs = jobs.lock().unwrap();
        let [piper, espeak] = &jobs[..] else {
            panic!("not two jobs: {jobs:?}");
        };
        assert_eq!(piper.program, Path::new("/opt/piper/piper"));
        let model = folder.path().join("voices").join("de").join("de_DE-a.onnx");
        assert_eq!(
            piper.args,
            [
                OsStr::new("--model"),
                model.as_os_str(),
                OsStr::new("--output_file"),
                piper.output.as_os_str()
            ]
        );
        assert_eq!(piper.stdin, "Start!");

        assert_eq!(espeak.program, Path::new("/usr/bin/espeak-ng"));
        let output = espeak.output.as_os_str();
        assert_eq!(
            espeak.args,
            [
                OsStr::new("-v"),
                OsStr::new("en"),
                OsStr::new("-w"),
                output,
                OsStr::new("--stdin")
            ]
        );
        // The text never becomes an argument.
        assert_eq!(espeak.stdin, "-v x");
    }

    #[test]
    fn a_program_told_to_stop_is_ended() {
        let Some(sleep) = find_program("sleep", std::env::var_os("PATH").as_deref()) else {
            eprintln!("skipped: no `sleep` program");
            return;
        };
        let job = Job {
            program: sleep,
            args: vec!["600".into()],
            stdin: String::new(),
            output: PathBuf::from("unused"),
        };
        let stop = Stop::default();
        stop.set();
        // Returns at all, long before the program would.
        let error = ProcessRunner.run(&job, &stop).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }

    /// A script that starts the engine and waits for it: both write their
    /// number, both are gone after the stop.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_is_stopped_with_those_it_started() {
        let folder = tempfile::tempdir().unwrap();
        let output = folder.path().join("pids");
        let script = "sleep 600 & echo \"$$ $!\" > \"$0\"; wait";
        let job = Job {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into(), output.clone().into()],
            stdin: String::new(),
            output: output.clone(),
        };
        let stop = Arc::new(Stop::default());
        let run = {
            let stop = stop.clone();
            std::thread::spawn(move || ProcessRunner.run(&job, &stop))
        };
        let pids = || fs::read_to_string(&output).unwrap_or_default();
        until(|| pids().ends_with('\n'));
        let state = |pid: &str| fs::read_to_string(format!("/proc/{pid}/stat")).ok();
        let written = pids();
        let (script, engine) = written.trim().split_once(' ').unwrap();
        assert!(state(engine).is_some());
        stop.set();
        assert!(run.join().unwrap().is_err());
        assert!(state(script).is_none());
        // Init may take a moment to wait for it: a zombie has ended too.
        until(|| state(engine).is_none_or(|stat| stat.contains(") Z ")));
    }

    /// A process that ended but was not waited for is still in `/proc`.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_stopped_program_is_reaped() {
        let folder = tempfile::tempdir().unwrap();
        let output = folder.path().join("pid");
        let job = Job {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                "echo $$ > \"$0\"; exec sleep 600".into(),
                output.clone().into(),
            ],
            stdin: String::new(),
            output: output.clone(),
        };
        let stop = Arc::new(Stop::default());
        let run = {
            let stop = stop.clone();
            std::thread::spawn(move || ProcessRunner.run(&job, &stop))
        };
        let pid = || fs::read_to_string(&output).unwrap_or_default();
        until(|| pid().ends_with('\n'));
        let process = Path::new("/proc").join(pid().trim());
        assert!(process.exists());
        stop.set();
        assert!(run.join().unwrap().is_err());
        assert!(!process.exists());
    }
}
