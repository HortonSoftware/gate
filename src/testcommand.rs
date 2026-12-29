//! A project's own test command, which `gate test` runs outside Studio: the one its project file
//! names (`"gate": {"test": {"command": ".."}}`), or the one a game written in Blood has anyway
//! (`transfusion`). Without one a project's tests are its Jest specs (`testrun`, `engine`).
//!
//! The command's exit code says whether the tests passed. A command that also writes a report
//! (JSON, to the path in `GATE_TEST_REPORT`; docs/agents.md, "A test command of the project's own")
//! gives `gate test --json` each test by name, in the fields of a Jest run.

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// Names the file the command may write its report to.
pub const REPORT: &str = "GATE_TEST_REPORT";

/// Set for the command. A `gate test` inside it (`bun run build && gate test`) finds it and runs
/// the Jest specs: the command again would never end.
pub const INSIDE: &str = "GATE_TEST_COMMAND";

/// What `tested` says for such a run where a Jest run says `place` or `copy`.
pub const RAN_IN: &str = "command";

/// The fields of `gate test --json` a report fills; null without one.
const FIELDS: [&str; 6] = ["numPassed", "numFailed", "numSkipped", "numTotal", "tests", "failures"];

/// The command that runs a project's tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestCommand {
    pub command: String,
    /// `project` (`gate.test.command` in the project file) or `package.blood` (a game written in
    /// Blood).
    pub from: &'static str,
    /// Where it runs: the project file's folder, or the one a Blood game's command runs in.
    pub dir: PathBuf,
    /// It takes one text to pick tests with, so several names go to it as one argument.
    one_name: bool,
}

/// What `gate test` runs for `project_file`: Some, its own command; None, its Jest specs. `jest`:
/// the caller named a Jest run (`--tier`, `--copy`). `inside`: this `gate test` was started by such
/// a command ([`INSIDE`]). Err: the project file's line is no command, or a Jest run was asked of
/// a game that can't have specs. A file that can't be read has no command here; the Jest run
/// says what is wrong with it.
pub fn choose(project_file: &Path, jest: bool, inside: bool) -> Result<Option<TestCommand>, String> {
    let folder = project_file.parent().unwrap_or(Path::new("."));
    let game = crate::transfusion::game_in(folder);
    if jest || inside {
        return match game {
            Some(g) => Err(g.no_specs(!jest)),
            None => Ok(None),
        };
    }
    let Some(v) = std::fs::read(project_file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return Ok(None) };
    match v.pointer("/gate/test/command") {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) if s.trim().is_empty() => {}
        Some(Value::String(s)) => return Ok(Some(TestCommand { command: s.clone(), from: "project", dir: folder.to_path_buf(), one_name: false })),
        Some(_) => return Err(format!("{}: gate.test.command must be a string (a shell command that runs the project's tests)", project_file.display())),
    }
    Ok(game.map(|g| TestCommand { command: g.test(), from: "package.blood", dir: g.home, one_name: true }))
}

/// How gate's messages name a run of the Jest specs in Studio, and how they name it in a project
/// with a test command of its own, where `gate test` alone runs that command.
const STUDIO_RUN: [(&str, &str); 6] = [
    ("plain gate test", "gate test --tier studio"),
    ("Plain gate test", "gate test --tier studio"),
    ("gate test (Studio)", "gate test --tier studio"),
    ("gate test without --copy", "gate test --tier studio"),
    ("without --copy they get", "with --tier studio they get"),
    ("run it alone: gate test ", "run it alone: gate test --tier studio "),
];

/// `message` of a Jest run as it is right in such a project. It is put right where it is printed,
/// not where it is written: a serve, which may be an older one, and the plugin write some of them.
pub fn name_the_tier(message: &str) -> String {
    STUDIO_RUN.iter().fold(message.to_string(), |m, (elsewhere, here)| m.replace(elsewhere, here))
}

impl TestCommand {
    /// The line to run: the command, and at its end the names `gate test` was given, each as one
    /// quoted argument.
    pub fn line(&self, names: &[String]) -> Result<String, String> {
        let one = [names.join(" ")];
        let names = if self.one_name && !names.is_empty() { &one } else { names };
        let mut line = self.command.clone();
        for n in names {
            line = format!("{line} {}", quote(n)?);
        }
        Ok(line)
    }

    /// Why the flags of a Jest run are refused.
    pub fn takes_no_jest_flags(&self) -> String {
        let jest = if self.from == "project" { "; for its Jest specs, if it has any, name the run too: --tier studio or --tier engine" } else { "" };
        format!(
            "this project's tests run outside Studio with a command of its own (`{}`), and --wait, --sound, --force, --workers, --file-timeout, --then-studio and --strict mean nothing to it. Drop them{jest}",
            self.command
        )
    }
}

/// `word` as one argument for the shell that runs the command (`land::shell`).
fn quote(word: &str) -> Result<String, String> {
    if cfg!(windows) {
        for_cmd(word)
    } else {
        Ok(for_sh(word))
    }
}

/// In sh nothing between single quotes is special but the quote itself.
fn for_sh(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// Between double quotes cmd takes everything as it stands but `%NAME%`, which it fills in. A `^`
/// inside the name stops that, and cmd drops a `^` only outside quotes, so with a `%` in the word
/// every character gets one, the quotes too. Backslashes before the closing quote are doubled for
/// the program, which would read `\"` as a quote.
///
/// Err for a `"` in the word: where the command is a batch file, cmd reads the arguments a second
/// time, and what stands behind the quote could run as a command.
fn for_cmd(word: &str) -> Result<String, String> {
    if word.chars().any(|c| c == '"' || c.is_control()) {
        return Err(format!("gate can't hand {word:?} on to the project's test command: cmd doesn't keep a double quote or a line break in one argument. Give a part of the test's name without it"));
    }
    let ending = word.len() - word.trim_end_matches('\\').len();
    let quoted = format!("\"{word}{}\"", "\\".repeat(ending));
    Ok(if word.contains('%') { quoted.chars().flat_map(|c| ['^', c]).collect() } else { quoted })
}

/// How a run came out.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// `gate test`'s exit code: 0 passed, 2 failed, 1 it couldn't run.
    pub code: i32,
    /// The command's own. None: it never started, or something ended it.
    pub exit: Option<i32>,
    /// `numPassed`, `tests` and the others a report fills; null without one.
    pub counts: Map<String, Value>,
    /// Why the exit code is 1.
    pub error: Option<String>,
    /// A report that couldn't be read.
    pub warning: Option<String>,
}

impl Outcome {
    fn couldnt(error: String) -> Outcome {
        Outcome { code: 1, exit: None, counts: no_counts(), error: Some(error), warning: None }
    }

    /// The line `gate test` ends with in text mode.
    pub fn text(&self, took: Duration) -> String {
        let secs = took.as_secs_f64();
        let n = |k: &str| self.counts[k].as_u64();
        match (n("numFailed"), n("numPassed"), n("numSkipped"), n("numTotal")) {
            (Some(failed), Some(passed), Some(skipped), Some(total)) => format!("Tests: {failed} failed, {passed} passed, {skipped} skipped, {total} total ({secs:.1} s)"),
            _ if self.code == 0 => format!("Tests passed ({secs:.1} s)"),
            _ => match self.exit {
                Some(c) => format!("Tests failed: the command ended with exit code {c} ({secs:.1} s)"),
                None => format!("Tests failed: the command was ended by a signal ({secs:.1} s)"),
            },
        }
    }
}

fn no_counts() -> Map<String, Value> {
    FIELDS.iter().map(|k| (k.to_string(), Value::Null)).collect()
}

/// Runs `line` in `dir` through the shell, without input. Its output is shown as it comes; with
/// `json_mode` all of it goes to stderr, since stdout is one JSON object then. No `limit`: it
/// takes as long as it takes (a first run may have a compiler to build).
pub fn run(line: &str, dir: &Path, json_mode: bool, limit: Option<Duration>) -> Outcome {
    // a new folder, so that a report found there is this run's
    let scratch = std::env::temp_dir().join(format!("gate-test-{}", crate::engine::nonce()));
    if let Err(e) = std::fs::create_dir_all(&scratch) {
        return Outcome::couldnt(format!("couldn't make {} for the tests' report: {e}", scratch.display()));
    }
    let file = scratch.join("report.json");
    let mut c = crate::land::shell(line);
    c.current_dir(dir).stdin(Stdio::null()).env(REPORT, &file).env(INSIDE, "1");
    if json_mode {
        c.stdout(Stdio::from(std::io::stderr()));
    }
    let ended = match limit {
        None => c.status().map(Some).map_err(|e| e.to_string()),
        Some(l) => within(&mut c, l),
    };
    let out = match ended {
        Ok(Some(status)) => judge(line, dir, status, read_report(&file)),
        Ok(None) => {
            let secs = limit.map_or(0, |l| l.as_secs());
            Outcome::couldnt(format!("the tests ran longer than --timeout {secs}, so gate stopped `{line}` and everything it had started. Give it more seconds, or leave --timeout out: there is no limit then"))
        }
        Err(e) => Outcome::couldnt(format!("couldn't start the project's test command `{line}` in {}: {e}", dir.display())),
    };
    let _ = std::fs::remove_dir_all(&scratch);
    out
}

/// What the end of the command and its report come to.
fn judge(line: &str, dir: &Path, status: ExitStatus, report: Option<Result<Map<String, Value>, String>>) -> Outcome {
    let exit = status.code();
    let (counts, warning) = match report {
        None => (None, None),
        Some(Ok(c)) => (Some(c), None),
        Some(Err(e)) => (None, Some(format!("the report of the project's test command can't be read ({e}), so gate goes by its exit code. The form of a report: docs/agents.md, \"A test command of the project's own\""))),
    };
    let (code, error) = match &counts {
        Some(c) if c["numFailed"] != 0 => (2, None),
        Some(c) if c["numTotal"] == 0 && status.success() => (1, Some("no test ran: the report of the project's test command has none in it. Check the names given to gate test; if there were none, check where the command looks for the tests".to_string())),
        Some(_) if !status.success() => (1, Some(format!("`{line}` ended with {status} and its report names no failed test, so something else went wrong: its output says what"))),
        None if !status.success() => match not_started(line, dir, exit) {
            Some(why) => (1, Some(format!("couldn't run the project's test command `{line}`: {why}. Install what it needs, or change gate.test.command in the project file"))),
            None => (2, None),
        },
        _ => (0, None),
    };
    Outcome { code, exit, counts: counts.unwrap_or_else(no_counts), error, warning }
}

/// Reads what the command wrote: `{"tests": [{"name", "status", "file"?, "durationMs"?,
/// "message"?}]}`, as the counts and lists of a Jest run. None: it wrote nothing.
fn read_report(file: &Path) -> Option<Result<Map<String, Value>, String>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Some(counts_of(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => Some(Err(e.to_string())),
    }
}

fn counts_of(text: &str) -> Result<Map<String, Value>, String> {
    // some editors and PowerShell put a byte order mark before UTF-8
    let v: Value = serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(text)).map_err(|e| format!("it isn't JSON: {e}"))?;
    let tests = v["tests"].as_array().ok_or("it has no list \"tests\"")?;
    let (mut jest, mut passed, mut failed, mut pending) = (vec![], 0, 0, 0);
    for (i, t) in tests.iter().enumerate() {
        let name = t["name"].as_str().ok_or_else(|| format!("tests[{i}] has no \"name\""))?;
        let messages: Vec<&str> = match t["status"].as_str() {
            Some("passed") => {
                passed += 1;
                vec![]
            }
            Some("failed") => {
                failed += 1;
                t["message"].as_str().into_iter().collect()
            }
            Some("pending") => {
                pending += 1;
                vec![]
            }
            _ => return Err(format!("tests[{i}] ({name}) has the status {}, not \"passed\", \"failed\" or \"pending\"", t["status"])),
        };
        jest.push(json!({"file": t["file"].as_str(), "name": name, "status": t["status"], "failureMessages": messages, "durationMs": t["durationMs"].as_number()}));
    }
    // one shape for both kinds of run: what a Jest run posts, through the same reader
    let mut all = crate::testrun::report(&json!({"numPassed": passed, "numFailed": failed, "numPending": pending, "numTotal": tests.len(), "tests": jest}));
    Ok(FIELDS.iter().map(|k| (k.to_string(), all[*k].take())).collect())
}

/// Why the shell couldn't start the command, when that is what its exit code says. sh has two
/// codes for it.
#[cfg(not(windows))]
fn not_started(_line: &str, _dir: &Path, exit: Option<i32>) -> Option<String> {
    matches!(exit, Some(126 | 127)).then(|| "the shell found no such program, or may not start it (its message is above)".to_string())
}

/// cmd ends with 1 when there is no such program, as most test runners do when a test failed. So
/// this looks for the program at the start of the line, where that is a plain name.
#[cfg(windows)]
fn not_started(line: &str, dir: &Path, exit: Option<i32>) -> Option<String> {
    /// The words cmd knows itself.
    const OWN: &str = " assoc break call cd chdir cls color copy date del dir echo endlocal erase exit for ftype goto if md mkdir mklink move path pause popd prompt pushd rd rem ren rename rmdir set setlocal shift start time title type ver verify vol ";
    let name = line.split_whitespace().next()?;
    if exit != Some(1) || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || OWN.contains(&format!(" {} ", name.to_ascii_lowercase())) {
        return None;
    }
    let endings = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut folders = std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&path));
    let there = folders.any(|d| endings.split(';').any(|e| d.join(format!("{name}{e}")).is_file()));
    (!there).then(|| format!("there is no `{name}` on the PATH here"))
}

/// Runs `c` for at most `limit`. None: it was still running, so it was ended with everything it had
/// started. (The job closes on return: what a command in time left running ends then, too.)
#[cfg(windows)]
fn within(c: &mut Command, limit: Duration) -> Result<Option<ExitStatus>, String> {
    let (mut child, job) = crate::engine::run::win::Job::start(c)?;
    let ended = wait(&mut child, limit)?;
    if ended.is_none() {
        job.kill();
        let _ = child.wait();
    }
    Ok(ended)
}

/// The same without job objects. The command stays in gate's process group, so that Ctrl-C still
/// reaches it; what it started is found by its parents. Each process is stopped before its
/// children are listed: it can't start another one meanwhile.
#[cfg(not(windows))]
fn within(c: &mut Command, limit: Duration) -> Result<Option<ExitStatus>, String> {
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    let ended = wait(&mut child, limit)?;
    if ended.is_none() {
        let signal = |what: &str, pids: &[u32]| {
            let _ = Command::new("kill").arg(what).args(pids.iter().map(|p| p.to_string())).stderr(Stdio::null()).status();
        };
        let mut all = vec![child.id()];
        let mut found = all.clone();
        while !found.is_empty() {
            signal("-STOP", &found);
            let ps = Command::new("ps").args(["-A", "-o", "pid=", "-o", "ppid="]).output().map(|o| o.stdout).unwrap_or_default();
            found = String::from_utf8_lossy(&ps)
                .lines()
                .filter_map(|l| {
                    let mut n = l.split_whitespace().map_while(|n| n.parse::<u32>().ok());
                    Some((n.next()?, n.next()?))
                })
                .filter(|(pid, parent)| all.contains(parent) && !all.contains(pid))
                .map(|(pid, _)| pid)
                .collect();
            all.extend(&found);
        }
        signal("-KILL", &all);
        let _ = child.wait();
    }
    Ok(ended)
}

/// Waits for `child`, at most `limit`. None: it still runs.
fn wait(child: &mut Child, limit: Duration) -> Result<Option<ExitStatus>, String> {
    let started = Instant::now();
    loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            return Ok(Some(s));
        }
        if started.elapsed() >= limit {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gate-testcommand-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(file: &Path, text: &str) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    #[test]
    fn the_project_file_names_the_command_and_a_jest_run_is_asked_for_by_name() {
        let d = scratch("choice");
        let p = d.join("default.project.json");
        let plain = |p: &Path| choose(p, false, false);
        // nothing there, or no JSON: the Jest run says so
        assert_eq!(plain(&p), Ok(None));
        write(&p, "{");
        assert_eq!(plain(&p), Ok(None));
        for none in [r#"{"name": "harbour"}"#, r#"{"gate": {"test": {"studioOnly": ["a"]}}}"#, r#"{"gate": {"test": {"command": " "}}}"#, r#"{"gate": {"test": "x"}}"#] {
            write(&p, none);
            assert_eq!(plain(&p), Ok(None), "{none}");
        }
        write(&p, r#"{"gate": {"test": {"command": "lune run tests"}}}"#);
        let own = plain(&p).unwrap().unwrap();
        assert_eq!((own.command.as_str(), own.from, &own.dir), ("lune run tests", "project", &d));
        assert!(own.takes_no_jest_flags().contains("`lune run tests`") && own.takes_no_jest_flags().contains("--tier studio"));
        // --tier or --copy, and a gate test inside the command: the specs
        assert_eq!(choose(&p, true, false), Ok(None));
        assert_eq!(choose(&p, false, true), Ok(None));
        write(&p, r#"{"gate": {"test": {"command": ["lune"]}}}"#);
        let e = plain(&p).unwrap_err();
        assert!(e.contains("default.project.json") && e.contains("gate.test.command must be a string"), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_game_in_blood_has_a_test_command_and_no_specs() {
        let d = scratch("blood");
        write(&d.join("package.blood"), "Package { name: \"harbour\", entry: \"start.main\", src: \"lib/start\" }\n");
        write(&d.join("games/gym/package.blood"), "Package { name: \"gym\", deps: [Dep { name: \"place\" }] }\n");
        let p = d.join("games/gym/default.project.json");
        write(&p, r#"{"name": "gym"}"#);
        let own = choose(&p, false, false).unwrap().unwrap();
        assert_eq!((own.command.as_str(), own.from, &own.dir), ("blood run -- test gym", "package.blood", &d));
        assert!(!own.takes_no_jest_flags().contains("--tier studio"), "it has no specs to send anybody to");
        for (jest, inside, says) in [(true, false, "run gate test without them"), (true, true, "run gate test without them"), (false, true, INSIDE)] {
            let e = choose(&p, jest, inside).unwrap_err();
            assert!(e.contains(says) && e.contains("`blood run -- test gym`"), "{e}");
        }
        // the project's own line goes before it, and runs in the game's folder
        write(&p, r#"{"gate": {"test": {"command": "blood run -- quick gym"}}}"#);
        let own = choose(&p, false, false).unwrap().unwrap();
        assert_eq!((own.command.as_str(), own.from, own.dir), ("blood run -- quick gym", "project", d.join("games/gym")));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Beside a command of the project's own every way to say "in Studio" names the tier: gate's
    /// own sentences here, and those a serve sends.
    #[test]
    fn a_studio_run_goes_by_its_tier_beside_a_command() {
        use crate::{copytest::ownership, engine};
        let project = Path::new("C:/wt/default.project.json");
        let refused = |worktree: Value, made: Value| {
            let c = json!({"id": "a", "file": "C:/h/gate-a.rbxl", "sourcePlace": 1, "version": null, "base": "00", "worktree": worktree, "commit": null, "created": "2026-12-12T00:00:00Z", "project": made});
            ownership(&serde_json::from_value(c).unwrap(), project, Some(Path::new("C:/wt"))).unwrap_err()
        };
        let mut said = vec![engine::TESTED_NOTE.to_string(), engine::INNER_LOOP_LINE.into(), engine::UNCONFIRMED_LINE.into(), engine::not_installed()];
        said.extend([refused(json!(null), json!(null)), refused(json!("C:/other"), json!(null)), refused(json!("C:/wt"), json!(null)), refused(json!("C:/wt"), json!("C:/wt/places/a.project.json"))]);
        for s in said {
            let here = name_the_tier(&s);
            assert!(here.contains("--tier studio"), "{here}");
            for elsewhere in ["lain gate test", "gate test (Studio)", "without --copy"] {
                assert!(!here.contains(elsewhere), "{here}");
            }
        }
        assert_eq!(name_the_tier("run it alone: gate test TS/door.spec"), "run it alone: gate test --tier studio TS/door.spec");
        // the runs it doesn't mean
        for same in ["run gate test again", "gate test --tier engine", "Make the copy with gate copy new --tests"] {
            assert_eq!(name_the_tier(same), same);
        }
    }

    #[test]
    fn each_name_is_one_argument_and_a_game_in_blood_gets_one_in_all() {
        let own = |one_name| TestCommand { command: "run it".into(), from: "project", dir: PathBuf::new(), one_name };
        let names = ["door".to_string(), "opens at dawn".to_string()];
        let q = |s: &str| quote(s).unwrap();
        assert_eq!(own(false).line(&[]).unwrap(), "run it");
        assert_eq!(own(false).line(&names).unwrap(), format!("run it {} {}", q("door"), q("opens at dawn")));
        assert_eq!(own(true).line(&[]).unwrap(), "run it");
        assert_eq!(own(true).line(&names).unwrap(), format!("run it {}", q("door opens at dawn")));
    }

    /// What the shells make of these is tried for real in tests/own_tests.rs.
    #[test]
    fn names_are_quoted_for_both_shells() {
        for (word, sh) in [("the door", "'the door'"), ("a&b", "'a&b'"), ("$HOME", "'$HOME'"), ("50%", "'50%'"), ("it's", r"'it'\''s'"), ("say \"hi\"", "'say \"hi\"'"), ("", "''")] {
            assert_eq!(for_sh(word), sh);
        }
        for (word, cmd) in [("the door", r#""the door""#), ("a&b", r#""a&b""#), ("$HOME", r#""$HOME""#), ("a^b", r#""a^b""#), ("it's", r#""it's""#), (r"src\", r#""src\\""#), ("", r#""""#), ("%A%", r#"^"^%^A^%^""#), ("5% &", r#"^"^5^%^ ^&^""#)] {
            assert_eq!(for_cmd(word).unwrap(), cmd);
        }
        for word in ["say \"hi\"", "a\" & echo b", "two\nlines"] {
            let e = for_cmd(word).unwrap_err();
            assert!(e.contains("a part of the test's name"), "{e}");
        }
    }

    #[test]
    fn a_report_fills_the_fields_of_a_jest_run() {
        let text = "\u{feff}{\"tests\": [
            {\"name\": \"the door opens\", \"file\": \"door_tests.blood\", \"status\": \"passed\", \"durationMs\": 12},
            {\"name\": \"the lamp burns\", \"status\": \"failed\", \"message\": \"\\u001b[31mit is dark\\u001b[0m\", \"file\": \"lamp_tests.blood\"},
            {\"name\": \"the tide\", \"status\": \"pending\"}]}";
        let c = Value::Object(counts_of(text).unwrap());
        assert_eq!(
            c,
            json!({
                "numPassed": 1, "numFailed": 1, "numSkipped": 1, "numTotal": 3,
                "tests": [
                    {"file": "door_tests.blood", "name": "the door opens", "status": "passed", "failureMessages": [], "durationMs": 12},
                    {"file": "lamp_tests.blood", "name": "the lamp burns", "status": "failed", "failureMessages": ["it is dark"], "durationMs": null},
                    {"file": null, "name": "the tide", "status": "pending", "failureMessages": [], "durationMs": null},
                ],
                "failures": [{"file": "lamp_tests.blood", "test": "the lamp burns", "message": "it is dark"}],
            })
        );
        for (bad, says) in [
            ("", "isn't JSON"),
            ("[]", "no list \"tests\""),
            (r#"{"tests": [{"status": "passed"}]}"#, "tests[0] has no \"name\""),
            (r#"{"tests": [{"name": "a", "status": "passed"}, {"name": "b", "status": "ok"}]}"#, "tests[1] (b) has the status \"ok\""),
            (r#"{"tests": [{"name": "a"}]}"#, "tests[0] (a) has the status null"),
        ] {
            let e = counts_of(bad).unwrap_err();
            assert!(e.contains(says), "{bad}: {e}");
        }
    }

    fn ended(code: i32) -> ExitStatus {
        #[cfg(windows)]
        return std::os::windows::process::ExitStatusExt::from_raw(code as u32);
        #[cfg(not(windows))]
        return std::os::unix::process::ExitStatusExt::from_raw(code << 8);
    }

    #[test]
    fn the_exit_code_speaks_and_a_report_knows_better() {
        let of = |code: i32, report: Option<&str>| judge("echo x", Path::new("."), ended(code), report.map(counts_of));
        let code = |code, report| of(code, report).code;
        let (good, bad, none) = (r#"{"tests": [{"name": "a", "status": "passed"}]}"#, r#"{"tests": [{"name": "a", "status": "failed"}]}"#, r#"{"tests": []}"#);
        assert_eq!((code(0, None), code(3, None)), (0, 2));
        assert_eq!((code(0, Some(good)), code(1, Some(bad)), code(0, Some(bad))), (0, 2, 2));
        // it failed, but no test did: it couldn't run, and the record of the tests is left alone
        let r = of(1, Some(good));
        assert_eq!((r.code, r.exit), (1, Some(1)));
        assert!(r.error.unwrap().contains("names no failed test"));
        assert_eq!(code(1, Some(none)), 1);
        // no test has that name
        assert!(of(0, Some(none)).error.unwrap().contains("no test ran"));
        // a report nobody can read never fails a run that passed
        let r = of(0, Some("oops"));
        assert_eq!((r.code, &r.counts["numTotal"], r.error), (0, &Value::Null, None));
        assert!(r.warning.unwrap().contains("isn't JSON"));
        assert_eq!(code(1, Some("oops")), 2);
        let secs = Duration::from_millis(1500);
        assert_eq!(of(1, Some(bad)).text(secs), "Tests: 1 failed, 0 passed, 0 skipped, 1 total (1.5 s)");
        assert_eq!(of(0, None).text(secs), "Tests passed (1.5 s)");
        assert_eq!(of(3, None).text(secs), "Tests failed: the command ended with exit code 3 (1.5 s)");
    }

    /// Both shells say it in their own way; cmd's is the exit code of any failed test run.
    #[test]
    fn a_program_that_isnt_there_is_no_failed_test() {
        let d = scratch("missing");
        let missing = if cfg!(windows) { 1 } else { 127 };
        let r = judge("gate-no-such-program \"a b\"", &d, ended(missing), None);
        assert_eq!(r.code, 1);
        assert!(r.error.unwrap().contains("couldn't run the project's test command `gate-no-such-program \"a b\"`"));
        #[cfg(windows)]
        {
            // cmd's own words, a program in the folder or on the PATH, and what is no plain name
            write(&d.join("mine.cmd"), "");
            for there in ["exit 1", "cd nowhere", "mine", "cmd /C exit 1", r".\none.cmd", "\"none\" x", "a&&b"] {
                assert_eq!(judge(there, &d, ended(1), None).code, 2, "{there}");
            }
            assert_eq!(judge("none", &d, ended(3), None).code, 2);
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
