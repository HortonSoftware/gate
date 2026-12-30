//! `gate test` in a project with a test command of its own (`src/testcommand.rs`): the real gate,
//! stand-in commands (a line for `cmd` and one for `sh`) and a stand-in `blood`, temporary homes.
//! No Studio and no serve: every run gets a port nothing listens on, so that one which took the
//! Jest way by mistake fails there.

mod common;

use common::temp_folder;
use gate::copies::{Copies, CopyEntry};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A home, and in it a git repo with a project in its top folder.
struct Rig {
    home: PathBuf,
    wt: PathBuf,
}

impl Rig {
    /// `test`: what the project file says as `gate.test`.
    fn new(name: &str, test: Value) -> Rig {
        let home = gate::server::canonical(&temp_folder(&format!("gate-own-tests-{name}"))).unwrap();
        let r = Rig { wt: home.join("wt"), home };
        r.write("default.project.json", &json!({"name": "harbour", "gate": {"test": test}, "tree": {"$className": "DataModel"}}).to_string());
        r.commit();
        r
    }

    fn write(&self, file: &str, text: &str) {
        let f = self.wt.join(file);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }

    fn commit(&self) {
        for args in [&["init", "-q"][..], &["config", "user.name", "test"], &["config", "user.email", "test@localhost"], &["add", "-A"], &["commit", "-q", "-m", "a project"]] {
            let out = std::process::Command::new("git").args(args).current_dir(&self.wt).output().unwrap();
            assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }

    /// `gate test ARGS` in `folder` of the repo: exit code, stdout, stderr.
    fn gate(&self, folder: &str, args: &[&str], env: &[(&str, &std::ffi::OsStr)]) -> (i32, String, String) {
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port().to_string()
        };
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_gate"));
        c.args(["test", "--port", &port]).args(args).current_dir(self.wt.join(folder)).env("USERPROFILE", &self.home).env("HOME", &self.home).env_remove("GATE_TEST_COMMAND");
        c.envs(env.iter().copied());
        let out = c.output().unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.code().unwrap(), text(&out.stdout), text(&out.stderr))
    }

    /// The same with `--json`: stdout must be one JSON object in one line.
    fn json(&self, folder: &str, args: &[&str], env: &[(&str, &std::ffi::OsStr)]) -> (i32, Value, String) {
        let (code, out, err) = self.gate(folder, &[&["--json"], args].concat(), env);
        assert_eq!(out.trim_end().lines().count(), 1, "{out}\n{err}");
        let v: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}\n{err}"));
        assert_eq!(v["exitCode"], code, "{v}");
        (code, v, err)
    }

    /// Registers copy `a` of the project in this home, and reads what `gate test` recorded on it.
    fn register(&self) {
        let file = self.home.join("a.rbxl");
        let e: CopyEntry = serde_json::from_value(json!({"id": "a", "file": file, "sourcePlace": 1, "version": null, "base": "00", "worktree": self.wt,
            "commit": null, "created": "2026-12-12T00:00:00Z", "project": self.wt.join("default.project.json")}))
        .unwrap();
        Copies::new(&self.home.join(".gate"))
            .update(|reg| {
                reg.copies.push(e);
                Ok(())
            })
            .unwrap();
    }

    fn tested(&self) -> Option<gate::copies::Tested> {
        Copies::new(&self.home.join(".gate")).get("a").unwrap().unwrap().tested
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// The line for this computer's shell.
fn line(cmd: &str, sh: &str) -> Value {
    json!({"command": if cfg!(windows) { cmd } else { sh }})
}

fn error(v: &Value) -> &str {
    v["error"].as_str().unwrap_or_else(|| panic!("no error: {v}"))
}

#[test]
fn a_projects_own_command_passes_or_fails_and_the_commit_is_recorded() {
    let r = Rig::new("exit", line("exit 0", "exit 0"));
    r.register();
    let (code, v, err) = r.json("", &[], &[]);
    assert_eq!(code, 0, "{v}\n{err}");
    assert_eq!((&v["tier"], &v["command"], &v["commandFrom"], &v["commandExit"]), (&json!("command"), &json!("exit 0"), &json!("project"), &json!(0)));
    for none in ["numPassed", "numFailed", "numSkipped", "numTotal", "tests", "failures", "error"] {
        assert!(v.as_object().unwrap().contains_key(none) && v[none].is_null(), "{none}: {v}");
    }
    assert_eq!((&v["tested"]["copies"], &v["tested"]["dirty"]), (&json!(["a"]), &json!(false)), "{v}");
    let t = r.tested().unwrap();
    assert_eq!((t.passed, t.ran_in.as_str(), t.partial), (true, "command", false));
    assert_eq!(v["tested"]["commit"], t.commit);

    // any other end is failed tests; names given: only some of them ran
    r.write("default.project.json", &json!({"name": "harbour", "gate": {"test": {"command": "exit 3"}}, "tree": {"$className": "DataModel"}}).to_string());
    let (code, v, err) = r.json("", &[], &[]);
    assert_eq!((code, &v["commandExit"], &v["error"]), (2, &json!(3), &Value::Null), "{v}\n{err}");
    let t = r.tested().unwrap();
    assert_eq!((t.passed, t.dirty), (false, true));
    r.write("default.project.json", &json!({"name": "harbour", "gate": {"test": line("rem", "true")}, "tree": {"$className": "DataModel"}}).to_string());
    let (code, v, err) = r.json("", &["door"], &[]);
    assert_eq!((code, &v["tested"]["partial"]), (0, &json!(true)), "{v}\n{err}");
}

#[test]
fn a_report_names_each_test() {
    let r = Rig::new("report", line(r#"copy /Y report.json "%GATE_TEST_REPORT%" >nul & exit 1"#, r#"cp report.json "$GATE_TEST_REPORT"; exit 1"#));
    r.write("report.json", r#"{"tests": [{"name": "the door opens", "file": "door", "status": "passed", "durationMs": 4}, {"name": "the lamp burns", "file": "lamp", "status": "failed", "message": "it is dark"}]}"#);
    let (code, v, err) = r.json("", &[], &[]);
    assert_eq!((code, &v["numPassed"], &v["numFailed"], &v["numSkipped"], &v["numTotal"]), (2, &json!(1), &json!(1), &json!(0), &json!(2)), "{v}\n{err}");
    assert_eq!(v["failures"], json!([{"file": "lamp", "test": "the lamp burns", "message": "it is dark"}]));
    assert_eq!(v["tests"][0], json!({"file": "door", "name": "the door opens", "status": "passed", "failureMessages": [], "durationMs": 4}));
    // no test failed, but the command did: it couldn't run, and nothing is recorded
    r.write("report.json", r#"{"tests": []}"#);
    let (code, v, _) = r.json("", &[], &[]);
    assert_eq!((code, &v["numTotal"], &v["tested"]), (1, &json!(0), &Value::Null), "{v}");
    assert!(error(&v).contains("names no failed test"), "{v}");

    // one that can't be read: a warning, and the exit code speaks
    let r = Rig::new("bad-report", line(r#"if exist "%GATE_TEST_REPORT%" (exit 9) else echo oops>"%GATE_TEST_REPORT%""#, r#"[ ! -e "$GATE_TEST_REPORT" ] && echo oops > "$GATE_TEST_REPORT""#));
    let (code, v, err) = r.json("", &[], &[]);
    assert_eq!((code, &v["numTotal"]), (0, &Value::Null), "{v}\n{err}");
    assert!(v["warnings"][0].as_str().unwrap().contains("isn't JSON"), "{v}");
}

#[test]
fn the_commands_output_never_mixes_with_the_json() {
    let r = Rig::new("output", line("echo loud& echo %GATE_TEST_REPORT%", "echo loud; echo $GATE_TEST_REPORT"));
    let (code, _, err) = r.json("", &[], &[]);
    let lines: Vec<&str> = err.lines().map(str::trim_end).collect();
    assert_eq!(code, 0, "{err}");
    assert!(lines[0].starts_with("testing: echo loud"), "{err}");
    let at = lines.iter().position(|l| *l == "loud").unwrap_or_else(|| panic!("{err}"));
    // the folder of the report goes with the run
    let report = Path::new(lines[at + 1]);
    assert!(report.is_absolute() && report.file_name().unwrap() == "report.json" && !report.parent().unwrap().exists(), "{err}");
    // as text: shown where the command wrote it, and one line of gate's at the end
    let (code, out, err) = r.gate("", &[], &[]);
    let lines: Vec<&str> = out.lines().map(str::trim_end).collect();
    assert_eq!((code, lines.len(), lines[0]), (0, 3, "loud"), "{out}\n{err}");
    assert!(lines[2].starts_with("Tests passed ("), "{out}");
}

/// What a program gets of a name, and what a script does.
#[test]
fn names_reach_the_command_as_they_were_given() {
    let gate = env!("CARGO_BIN_EXE_gate");
    // gate itself is the program: it says which file it couldn't read
    let r = Rig::new("names", json!({"command": format!("\"{gate}\" world textconv")}));
    let mut names = vec!["door", "the door", "a&b", "$HOME", "%PATH%", "%PATH:~0,3%", "50% off & more", "it's", "a^b|c", r"src\"];
    if !cfg!(windows) {
        names.extend(["say \"hi\"", "$(echo x)", "`echo x`"]);
    }
    for name in names {
        let (code, _, err) = r.gate("", &[name], &[]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains(&format!("read {name}: ")), "{name}: {err}");
    }

    // a script gets them one by one, those behind -t too
    let r = Rig::new("script", line(r".\args.cmd", "sh args.sh"));
    r.write("args.cmd", "@echo off\r\necho %*>args.txt\r\n");
    r.write("args.sh", "for a; do printf '\"%s\" ' \"$a\"; done > args.txt\n");
    let (code, _, err) = r.gate("", &["the door", "a&b", "-t", "%PATH% opens"], &[]);
    assert_eq!(code, 0, "{err}");
    let args = || std::fs::read_to_string(r.wt.join("args.txt")).unwrap().trim().to_string();
    assert_eq!(args(), r#""the door" "a&b" "%PATH% opens""#);

    // cmd reads a script's arguments twice, so a quote in one could run what stands behind it
    if cfg!(windows) {
        std::fs::remove_file(r.wt.join("args.txt")).unwrap();
        let (code, v, _) = r.json("", &["say \"a & echo more\""], &[]);
        assert_eq!(code, 1, "{v}");
        assert!(error(&v).contains("a part of the test's name"), "{v}");
        assert!(!r.wt.join("args.txt").exists(), "nothing ran");
    }
}

/// The PATH without any folder that holds a `blood`, after `first`.
fn path_with(first: Option<&Path>) -> std::ffi::OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let has_blood = |d: &PathBuf| ["blood", "blood.exe", "blood.cmd", "blood.bat"].iter().any(|f| d.join(f).is_file());
    std::env::join_paths(first.map(Path::to_path_buf).into_iter().chain(std::env::split_paths(&path).filter(|d| !has_blood(d)))).unwrap()
}

#[test]
fn a_game_in_blood_is_tested_by_its_repos_own_command() {
    let r = Rig::new("blood", Value::Null);
    r.write("package.blood", "Package { name: \"harbour\", entry: \"start.main\", src: \"lib/start\" }\n");
    r.write("games/gym/package.blood", "Package { name: \"gym\", deps: [Dep { name: \"place\" }] }\n");
    // .out isn't built: these tests don't need it
    let project = |test: Value| json!({"name": "gym", "gate": {"test": test}, "tree": {"$className": "DataModel", "ReplicatedStorage": {"$path": ".out/Blood"}}}).to_string();
    r.write("games/gym/default.project.json", &project(Value::Null));
    r.commit();

    // no `blood` here: said before anything runs
    let none = path_with(None);
    let (code, v, _) = r.json("games/gym", &[], &[("PATH", &none)]);
    assert_eq!(code, 1, "{v}");
    assert!(error(&v).contains("no `blood` on the PATH") && error(&v).contains("gate.test.command"), "{v}");

    // a stand-in for it, which notes in the folder it runs in what it was given
    let bin = r.home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    if cfg!(windows) {
        std::fs::write(bin.join("blood.cmd"), "@echo off\r\necho %*>said.txt\r\n").unwrap();
    } else {
        let f = bin.join("blood");
        std::fs::write(&f, "#!/bin/sh\nprintf '%s %s %s %s' \"$1\" \"$2\" \"$3\" \"$4\" > said.txt\n[ -z \"$5\" ] || printf ' \"%s\"' \"$5\" >> said.txt\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let path = path_with(Some(&bin));
    let env: &[(&str, &std::ffi::OsStr)] = &[("PATH", &path)];
    let said = || std::fs::read_to_string(r.wt.join("said.txt")).unwrap_or_default().trim().to_string();
    let (code, v, err) = r.json("games/gym", &[], env);
    assert_eq!(code, 0, "{v}\n{err}");
    assert_eq!((v["command"].as_str(), v["commandFrom"].as_str()), (Some("blood run -- test gym"), Some("package.blood")));
    assert_eq!(said(), "run -- test gym");
    // its command takes one text to pick tests with
    let (code, _, err) = r.json("games/gym", &["door", "-t", "opens at dawn"], env);
    assert_eq!((code, said().as_str()), (0, "run -- test gym \"door opens at dawn\""), "{err}");

    // it has no specs, so there is no Jest run of it, by whatever name
    std::fs::remove_file(r.wt.join("said.txt")).unwrap();
    for args in [&["--copy"][..], &["--copy", "a"], &["--tier", "studio"], &["--tier", "engine"], &["--tier", "auto"]] {
        let (code, v, _) = r.json("games/gym", args, env);
        assert_eq!(code, 1, "{args:?}: {v}");
        assert!(error(&v).contains("no Jest specs") && error(&v).contains("run gate test without them"), "{args:?}: {v}");
    }
    let (code, v, _) = r.json("games/gym", &["--wait"], env);
    assert_eq!(code, 1, "{v}");
    assert!(error(&v).contains("--wait") && error(&v).contains("blood run -- test gym"), "{v}");
    let (code, v, _) = r.json("games/gym", &[], &[("PATH", &path), ("GATE_TEST_COMMAND", "1".as_ref())]);
    assert_eq!(code, 1, "{v}");
    assert!(error(&v).contains("GATE_TEST_COMMAND") && error(&v).contains("blood run -- test gym"), "{v}");
    assert_eq!(said(), "", "nothing ran");

    // the project's own line goes before it, and needs no `blood`
    r.write("games/gym/default.project.json", &project(json!({"command": "exit 0"})));
    let (code, v, err) = r.json("games/gym", &[], &[("PATH", &none)]);
    assert_eq!((code, v["commandFrom"].as_str()), (0, Some("project")), "{v}\n{err}");
}

/// `gate workflow` is what an agent reads before anything else: for a game in Blood it sends nobody
/// to a copy for the tests. Any other project reads what it always read.
#[test]
fn the_handoff_of_a_game_in_blood_asks_for_no_copy_to_test_in() {
    let r = Rig::new("handoff", Value::Null);
    r.write("package.blood", "Package { name: \"harbour\", entry: \"start.main\", src: \"lib/start\" }\n");
    r.write("games/gym/package.blood", "Package { name: \"gym\", deps: [Dep { name: \"place\" }] }\n");
    let handoff = |project: &str, workflow: &str| {
        r.write(project, &json!({"name": "gym", "gate": {"workflow": workflow}, "tree": {"$className": "DataModel"}}).to_string());
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_gate")).args(["workflow", "--json", "--project", project]).current_dir(&r.wt).env("USERPROFILE", &r.home).env("HOME", &r.home).output().unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!((out.status.code(), &v["workflow"], &v["requireCopy"]), (Some(0), &json!(workflow), &json!(true)), "{v}");
        v["handoff"].as_str().unwrap().to_string()
    };
    for (workflow, before) in [
        ("solo", "Test in a private copy, integrate the tested branch and run gate land when authorized."),
        ("team", "Test in a private copy, submit a pull request to the integration branch and stop. Only the designated integration owner runs gate land --integration-owner after review."),
    ] {
        assert_eq!(handoff("default.project.json", workflow), before);
        let blood = handoff("games/gym/default.project.json", workflow);
        let rest = before.strip_prefix("Test in a private copy").unwrap();
        assert!(blood.starts_with("Test with gate test") && blood.contains("needs no copy") && blood.contains(rest), "{blood}");
    }
}

#[test]
fn a_jest_run_is_asked_for_by_name_and_is_what_a_gate_test_inside_the_command_does() {
    let gate = env!("CARGO_BIN_EXE_gate");
    // the port is one nothing listens on; the command would never end if it ran itself again
    let r = Rig::new("inside", json!({"command": format!("\"{gate}\" test --port 1")}));
    let no_specs = "has no spec modules";
    let (code, _, err) = r.gate("", &[], &[]);
    assert_eq!((code, err.matches("testing: ").count(), err.matches(no_specs).count()), (2, 1, 1), "{err}");
    for (args, env) in [(&["--tier", "studio"][..], &[][..]), (&["--tier", "engine"], &[]), (&["--copy", "a"], &[]), (&[], &[("GATE_TEST_COMMAND", "1".as_ref())])] {
        let (code, v, err) = r.json("", args, env);
        assert_eq!(code, 1, "{args:?}: {v}");
        // and it names both ways
        assert!(error(&v).contains(no_specs) && error(&v).contains(r#""gate": {"test": {"command": "..""#), "{args:?}: {v}");
        assert!(!err.contains("testing: "), "{args:?}: {err}");
    }
}

#[test]
fn flags_that_only_a_jest_run_knows_are_refused_with_a_command() {
    let r = Rig::new("flags", line("echo ran>ran.txt", "echo ran > ran.txt"));
    for args in [&["--wait"][..], &["--sound"], &["--force"], &["--workers", "2"], &["--file-timeout", "9"], &["--then-studio"], &["--strict"]] {
        let (code, v, _) = r.json("", args, &[]);
        assert_eq!(code, 1, "{args:?}: {v}");
        assert!(error(&v).contains(args[0]) && error(&v).contains("--tier studio"), "{args:?}: {v}");
    }
    assert!(!r.wt.join("ran.txt").exists(), "nothing ran");
    // without a command they say what they said before
    let r = Rig::new("no-command", Value::Null);
    let (code, v, _) = r.json("", &["--workers", "2"], &[]);
    assert_eq!((code, error(&v)), (1, "--workers, --file-timeout, --then-studio and --strict are for --tier engine (or auto); plain gate test runs in Studio"));
}

#[test]
fn a_command_that_isnt_there_couldnt_run() {
    let r = Rig::new("missing", json!({"command": "gate-no-such-program all"}));
    let (code, v, err) = r.json("", &[], &[]);
    assert_eq!((code, &v["tested"]), (1, &Value::Null), "{v}\n{err}");
    assert!(error(&v).contains("couldn't run the project's test command `gate-no-such-program all`"), "{v}");
}

/// `--timeout` ends the command with what it started, also what it left running behind it. (Without
/// `--timeout` nothing here has a limit.)
#[test]
fn timeout_stops_the_command_and_what_it_started() {
    // each of the two runs for five minutes, and holds a file open or says its pid
    let r = Rig::new("timeout", line("start /b ping -n 300 127.0.0.1 >behind.txt & ping -n 300 127.0.0.1 >front.txt", "sleep 300 & echo $! > behind.txt; sleep 300 & echo $! > front.txt; wait"));
    let files = ["behind.txt", "front.txt"].map(|f| r.wt.join(f));
    // a busy PC may not have started them in three seconds: then the command gets more
    let ran = [3, 30, 100].into_iter().any(|secs: u64| {
        let started = Instant::now();
        let (code, v, err) = r.json("", &["--timeout", &secs.to_string()], &[]);
        assert!(started.elapsed() < Duration::from_secs(250), "gate waited for them: {v}");
        assert_eq!((code, &v["commandExit"], &v["tested"]), (1, &Value::Null, &Value::Null), "{v}\n{err}");
        assert!(error(&v).contains(&format!("--timeout {secs},")), "{v}");
        files.iter().all(|f| f.is_file())
    });
    assert!(ran, "the command never got to start both");
    for f in &files {
        let gone = || {
            if cfg!(windows) {
                std::fs::remove_file(f).is_ok()
            } else {
                let pid = std::fs::read_to_string(f).unwrap();
                !std::process::Command::new("kill").args(["-0", pid.trim()]).output().unwrap().status.success()
            }
        };
        let ended = (0..300).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            gone()
        });
        assert!(ended, "what wrote {} still runs", f.display());
    }
}
