//! Games written in Blood with Roblox Transfusion
//! (https://github.com/HortonSoftware/roblox-transfusion). All that gate knows of them is here.
//!
//! Such a repo has a command of its own, `blood run -- WHAT GAME`, which the `package.blood` at
//! its top starts. Its games stand in `games/<name>/`, each with a `package.blood` and a
//! Rojo-format project file; `blood run -- build <name>` turns one into Luau in
//! `games/<name>/.out`, which the project file maps. So `gate land` builds such a game without a
//! `gate.land.build` line, and a push of one that isn't built says how to build it.
//! `blood run -- test <name>` plays its tests outside Studio, and `gate test` runs that without a
//! `gate.test.command` line. The build also leaves maps, from the lines of that Luau back to the
//! lines of Blood they were written in: an edit made in Studio is named by the line somebody has to
//! change.

use std::path::{Path, PathBuf};

/// Where a build of such a game writes, in the game's folder.
const OUT: &str = ".out";
/// The maps in there: `maps/Blood/game/mech.luau.map` belongs to `Blood/game/mech.luau`.
const MAPS: &str = "maps";

/// A game, and the folder its repo's command runs in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    /// The folder whose `package.blood` starts the command (the top of the repo).
    pub home: PathBuf,
    /// Its folder's name in `games/`: what the command calls it.
    pub name: String,
}

impl Game {
    /// The shell command that builds it, run in `home`.
    pub fn build(&self) -> String {
        format!("blood run -- build {}", self.name)
    }

    /// The shell command that plays its tests, run in `home`. One more argument picks those that
    /// have it in their name; any further one is ignored.
    pub fn test(&self) -> String {
        format!("blood run -- test {}", self.name)
    }

    /// Why a Jest run of it is refused. `inside`: nobody asked for one by name, but this
    /// `gate test` was started by the project's own test command (`testcommand::INSIDE`).
    pub fn no_specs(&self, inside: bool) -> String {
        if inside {
            return format!("this gate test was started by the project's own test command ({} is set), where it means Jest specs, and a game written in Blood has none. Let that command run `{}` in {} instead", crate::testcommand::INSIDE, self.test(), self.home.display());
        }
        "a game written in Blood has no Jest specs, so --tier and --copy have nothing to run here. Its tests play outside Studio: run gate test without them".to_string()
    }
}

/// What `gate workflow` tells whoever works on such a game: the words for "Test in a private copy",
/// and a sentence for the end.
pub const HANDOFF: (&str, &str) = (
    "Test with gate test, which plays this game outside Studio and needs no copy",
    " A private copy is required only for a push: make one for how the game looks and for its world.",
);

/// The game in `folder`: `<home>/games/<name>` with a `package.blood` that takes the framework's
/// words (`Dep { name: "place" }`), below a `package.blood` that starts the command
/// (`entry: "start.main"`). None: something else.
pub fn game_in(folder: &Path) -> Option<Game> {
    let name = folder.file_name()?.to_str()?;
    let games = folder.parent()?;
    let home = games.parent()?;
    if games.file_name()? != "games" || !is_name(name) {
        return None;
    }
    let says = |dir: &Path, what: &str| package(dir).is_some_and(|p| p.contains(what));
    (says(folder, r#"name:"place""#) && says(home, r#"entry:"start.main""#)).then(|| Game { home: home.to_path_buf(), name: name.to_string() })
}

/// For a file or folder a project maps and that isn't there: what to do, when it is the output of
/// such a game's build.
pub fn unbuilt(missing: &Path) -> Option<String> {
    // a project read from its own folder names it as `./.out/..`, which doesn't say which game it is
    let missing = std::path::absolute(missing).ok()?;
    let out = missing.ancestors().find(|p| p.file_name().is_some_and(|n| n == OUT))?;
    let game = game_in(out.parent()?)?;
    if out.exists() {
        // also right in the checkout of a land that has just built
        return Some(format!("the game's last build didn't write it: run `{}` once more, and if it is still missing, the game no longer makes it, so take it out of the project file", game.build()));
    }
    Some(format!("the game's build writes it: run `{}` in {}", game.build(), game.home.display()))
}

/// For a land that runs no build (`source`: what decided that, as in `land::Build`): why nothing of
/// the game would land, and what to do. None: not such a game, or its output is there.
pub fn no_build(project_folder: &Path, source: &str) -> Option<String> {
    let game = game_in(project_folder)?;
    if project_folder.join(OUT).exists() {
        return None;
    }
    let why = match source {
        "flag" => "--build is empty: leave it out",
        "project" => "gate.land.build in the project file is empty: take it out",
        _ => "the package.json beside the project file has no build script: take that file out, or give it one",
    };
    Some(format!("nothing was built, and this game's Luau comes from its build (`{}`). {why}, then land again", game.build()))
}

/// What a game's build left beside a file of Luau it made: the lines of Blood it was written in.
#[derive(Debug)]
pub struct Map {
    game: String,
    rows: String,
}

impl Map {
    /// The map of the file `luau`. None: another project's file, or the build left no map.
    pub fn of(luau: &Path) -> Option<Map> {
        let out = luau.ancestors().find(|p| p.file_name().is_some_and(|n| n == OUT))?;
        let game = game_in(out.parent()?)?.name;
        let mut map = out.join(MAPS).join(luau.strip_prefix(out).ok()?).into_os_string();
        map.push(".map");
        Some(Map { game, rows: std::fs::read_to_string(map).ok()? })
    }

    /// Where line `line` (1-based) of the Luau was written: `games/gym/mech.blood:41` for one of
    /// the game's own files, seen from the top of the repo. None: no file of the repo holds it.
    pub fn at(&self, line: usize) -> Option<String> {
        let (file, at) = blood_line(&self.rows, line)?;
        Some(match file.strip_prefix("game/") {
            Some(own) => format!("games/{}/{own}:{at}", self.game),
            // the framework's (`place/`) or a tool's (`lib/<tool>/`): as the map names it
            None => format!("{file}:{at}"),
        })
    }
}

/// The file and line a map gives for a line of Luau. A map has a row `LUAU BLOOD` (two line
/// numbers) where another line of Blood begins, in the order of the Luau, under the `# <file>` it
/// is in; a line of Luau belongs to the last row at or before it. None: it stands before the first
/// row, or it comes from Blood's own library (`# std`).
fn blood_line(map: &str, line: usize) -> Option<(&str, usize)> {
    let mut file = "";
    let mut found = None;
    for row in map.lines() {
        if let Some(name) = row.strip_prefix("# ") {
            file = name.trim();
            continue;
        }
        let mut numbers = row.split_whitespace().map_while(|n| n.parse::<usize>().ok());
        let (Some(luau), Some(blood)) = (numbers.next(), numbers.next()) else { continue };
        if luau > line {
            break;
        }
        found = Some((file, blood));
    }
    found.filter(|(file, _)| !file.is_empty() && *file != "std")
}

/// Err: there is no `blood` on this process's PATH, and what to do; `or` is the way around it.
pub fn need_blood(or: &str) -> Result<(), String> {
    if on_path(std::env::var_os("PATH")) {
        return Ok(());
    }
    Err(format!("this game is written in Blood, and there is no `blood` on the PATH here. Install it (https://github.com/anomalyco/blood; the README of Roblox Transfusion says what else a computer needs), open a new terminal and run this again, or {or}"))
}

fn on_path(path: Option<std::ffi::OsString>) -> bool {
    // what cmd and sh would start for `blood`
    let files: &[&str] = if cfg!(windows) { &["blood.exe", "blood.cmd", "blood.bat"] } else { &["blood"] };
    path.is_some_and(|p| std::env::split_paths(&p).any(|d| files.iter().any(|f| d.join(f).is_file())))
}

/// The framework's own rule for a game's name. It goes into a shell command, so nothing else is taken.
fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The `package.blood` in `dir`, without its comment lines and without any space, so that
/// `name:"place"` is found however it is laid out.
fn package(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("package.blood")).ok()?;
    Some(text.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(|l| l.chars()).filter(|c| !c.is_whitespace()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gate-transfusion-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(dir: &Path, file: &str, text: &str) {
        let p = dir.join(file);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    const GAME: &str = "/// A lamp.\nPackage { name: \"hello\", caps: [], deps: [Dep { name: \"place\" }], test_deps: [Dep { name: \"stage\" }] }\n";

    #[test]
    fn a_game_is_known_in_the_frameworks_repo_and_in_one_of_its_own() {
        let d = scratch("known");
        // the framework's own repo writes its package over several lines
        write(&d, "package.blood", "/// The command of this repo.\nPackage {\n    name: \"transfusion\"\n    entry: \"start.main\"\n    src: \"command\"\n}\n");
        write(&d, "games/gym/package.blood", GAME);
        let gym = Game { home: d.clone(), name: "gym".into() };
        assert_eq!(game_in(&d.join("games/gym")), Some(gym.clone()));
        assert_eq!((gym.build(), gym.test()), ("blood run -- build gym".into(), "blood run -- test gym".into()));
        // a repo that `begin` made
        write(&d, "package.blood", "Package { name: \"harbour\", entry: \"start.main\", src: \"lib/start\" }\n");
        write(&d, "games/lava_run2/package.blood", GAME);
        assert_eq!(game_in(&d.join("games/lava_run2")).unwrap().name, "lava_run2");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nothing_else_is_taken_for_one() {
        let d = scratch("others");
        let top = "Package { name: \"harbour\", entry: \"start.main\", src: \"lib/start\" }\n";
        write(&d, "package.blood", top);
        // no package of its own
        write(&d, "games/gym/default.project.json", "{}");
        assert_eq!(game_in(&d.join("games/gym")), None);
        // a Blood program that isn't a game: it doesn't take the framework's words
        write(&d, "games/tool/package.blood", "// Dep { name: \"place\" }\nPackage { name: \"tool\", deps: [Dep { name: \"words\" }] }\n");
        assert_eq!(game_in(&d.join("games/tool")), None);
        // not in games/
        write(&d, "src/gym/package.blood", GAME);
        assert_eq!(game_in(&d.join("src/gym")), None);
        // a name the framework gives no game, and that a shell would read as more than a name
        write(&d, "games/a&b/package.blood", GAME);
        assert_eq!(game_in(&d.join("games/a&b")), None);
        // a repo without the command
        write(&d, "games/gym/package.blood", GAME);
        write(&d, "package.blood", "Package { name: \"other\", entry: \"main.main\" }\n");
        assert_eq!(game_in(&d.join("games/gym")), None);
        std::fs::remove_file(d.join("package.blood")).unwrap();
        assert_eq!(game_in(&d.join("games/gym")), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_a_build_would_write_says_how_to_build() {
        let d = scratch("unbuilt");
        write(&d, "package.blood", "Package { name: \"harbour\", entry: \"start.main\", src: \"lib/start\" }\n");
        write(&d, "games/harbour/package.blood", GAME);
        let why = unbuilt(&d.join("games/harbour/.out/Blood")).unwrap();
        assert!(why.contains("`blood run -- build harbour`") && why.contains(&d.display().to_string()), "{why}");
        // a file of the game itself, or another project's missing output
        assert_eq!(unbuilt(&d.join("games/harbour/models/Hud.model.json")), None);
        assert_eq!(unbuilt(&d.join("out/shared")), None);
        // built, and still not there: the same build again isn't all there is to say
        write(&d, "games/harbour/.out/Blood/init.luau", "");
        let why = unbuilt(&d.join("games/harbour/.out/Shop.model.json")).unwrap();
        assert!(why.contains("still missing") && why.contains("project file"), "{why}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_land_without_a_build_says_why_nothing_is_there() {
        let d = scratch("nobuild");
        write(&d, "package.blood", "Package { name: \"harbour\", entry: \"start.main\", src: \"lib/start\" }\n");
        write(&d, "games/harbour/package.blood", GAME);
        let harbour = d.join("games/harbour");
        for (source, word) in [("flag", "--build is empty"), ("project", "gate.land.build"), ("none", "package.json")] {
            let why = no_build(&harbour, source).unwrap();
            assert!(why.contains(word) && why.contains("`blood run -- build harbour`"), "{why}");
        }
        assert_eq!(no_build(&d, "none"), None);
        // somebody keeps the output in git
        write(&harbour, ".out/Blood/init.luau", "");
        assert_eq!(no_build(&harbour, "flag"), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_line_of_luau_leads_back_to_blood_by_the_builds_map() {
        let map = "# game/mech.blood\n12 41\n14 43\n\n# std\n30 7\n# place/tree.blood\n40 5\n";
        // before the first row; on a row; between two; the last row before a new file
        assert_eq!(blood_line(map, 11), None);
        assert_eq!(blood_line(map, 12), Some(("game/mech.blood", 41)));
        assert_eq!(blood_line(map, 13), Some(("game/mech.blood", 41)));
        assert_eq!(blood_line(map, 29), Some(("game/mech.blood", 43)));
        // Blood's own library is no file of the repo; past the last row
        assert_eq!(blood_line(map, 31), None);
        assert_eq!(blood_line(map, 900), Some(("place/tree.blood", 5)));
        // rows without a file, no rows, and what is no map at all
        assert_eq!(blood_line("1 2\n", 1), None);
        assert_eq!(blood_line("", 1), None);
        assert_eq!(blood_line("{\"version\": 3}\n", 1), None);
    }

    #[test]
    fn what_a_game_built_names_the_file_and_line_it_was_written_in() {
        let d = scratch("written");
        write(&d, "package.blood", "Package { name: \"harbour\", entry: \"start.main\", src: \"lib/start\" }\n");
        write(&d, "games/gym/package.blood", GAME);
        let mech = d.join("games/gym/.out/Blood/game/mech.luau");
        // no map (a build before there were any) is no error
        assert!(Map::of(&mech).is_none());
        write(&d, "games/gym/.out/maps/Blood/game/mech.luau.map", "# game/mech.blood\n12 41\n# game/parts/seat.blood\n20 3\n# place/tree.blood\n30 5\n# lib/words/lines.blood\n40 9\n");
        let map = Map::of(&mech).unwrap();
        let at = |line: usize| map.at(line);
        assert_eq!(at(3), None);
        // the game's own folder, seen from the top of the repo; the framework's and a tool's as they are
        assert_eq!(at(13).as_deref(), Some("games/gym/mech.blood:41"));
        assert_eq!(at(20).as_deref(), Some("games/gym/parts/seat.blood:3"));
        assert_eq!(at(31).as_deref(), Some("place/tree.blood:5"));
        assert_eq!(at(41).as_deref(), Some("lib/words/lines.blood:9"));
        // another project's file, with a map or without
        write(&d, "src/.out/maps/Blood/main.luau.map", "# game/main.blood\n1 1\n");
        assert!(Map::of(&d.join("src/.out/Blood/main.luau")).is_none());
        assert!(Map::of(&d.join("out/server/Main.server.luau")).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn blood_is_looked_for_on_the_path() {
        let d = scratch("path");
        let bin = d.join("bin");
        write(&bin, if cfg!(windows) { "blood.cmd" } else { "blood" }, "");
        let path = |dirs: &[&PathBuf]| Some(std::env::join_paths(dirs).unwrap());
        assert!(on_path(path(&[&d, &bin])));
        assert!(!on_path(path(&[&d])));
        assert!(!on_path(None));
        let _ = std::fs::remove_dir_all(&d);
    }
}
