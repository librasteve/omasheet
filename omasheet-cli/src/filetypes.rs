// Copyright (c) 2026 Stephen Roe

//! Telling a Linux desktop that Omasheet opens `.omx` and `.parquet` files,
//! so that a double click on one opens it here.
//!
//! The pacman package does this itself: it ships a launcher entry with
//! `MimeType=` and the `.omx` type in `/usr/share/mime`. An install that
//! unpacks the package somewhere of its own, as OmaStore does, writes its own
//! launcher entry with no `MimeType=` and no `%f`, and registers no type, so
//! the desktop does not know Omasheet opens anything. `register` puts that
//! right for the user, in `~/.local/share`, and `ensure` does the same
//! quietly when the app starts.
//!
//! `.omx` is Omasheet's own type, so Omasheet is made its default. Parquet
//! files are only made to open here by default when asked (`--parquet`), as
//! another app may already open them.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The type of an `.omx` file, as `pkgbuild/omasheet.xml` declares it.
pub const OMX: &str = "application/x-omasheet";
/// The type of a `.parquet` file, as shared-mime-info declares it.
pub const PARQUET: &str = "application/vnd.apache.parquet";
/// What the launcher entry says Omasheet opens: as the package's own entry.
const OPENS: [&str; 4] = [
    OMX,
    PARQUET,
    "text/csv",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
];
/// The `.omx` type, as the package installs it.
const MIME_XML: &str = include_str!("../../pkgbuild/omasheet.xml");
/// The hidden launcher entry written when no entry runs this program.
const OWN_ENTRY: &str = "omasheet-open.desktop";

/// Where the desktop looks for types and launcher entries.
pub struct Dirs {
    /// `$XDG_DATA_HOME`, the user's own: `~/.local/share`.
    pub home: PathBuf,
    /// `$XDG_DATA_DIRS`, the system's: `/usr/local/share`, `/usr/share`.
    pub system: Vec<PathBuf>,
    /// Run the desktop's own tools (`update-mime-database`, `xdg-mime`):
    /// off in tests, which must not change the defaults of the machine.
    pub tools: bool,
}

impl Dirs {
    /// The directories of this session, as the XDG Base Directory
    /// specification has them.
    pub fn from_env() -> Option<Dirs> {
        let home = match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(std::env::var_os("HOME")?).join(".local/share"),
        };
        let system = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into())
            .split(':')
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .collect();
        Some(Dirs {
            home,
            system,
            tools: true,
        })
    }

    fn all(&self) -> impl Iterator<Item = &PathBuf> {
        std::iter::once(&self.home).chain(&self.system)
    }

    /// The file that registers the `.omx` type, wherever it is.
    fn mime_xml(&self) -> Option<PathBuf> {
        self.all()
            .map(|d| d.join("mime/packages/omasheet.xml"))
            .find(|p| p.is_file())
    }
}

/// A launcher entry that runs this program.
#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    /// Its name to the desktop, such as `omasheet.desktop`.
    pub id: String,
    /// It is given the file to open (`%f`), and says it opens `.omx` files.
    pub opens_files: bool,
    /// It is the user's own, and may be changed.
    pub user: bool,
}

/// The launcher entry that runs `exe`: the user's own first, as the desktop
/// reads them, then the system's.
pub fn entry(dirs: &Dirs, exe: &Path) -> Option<Entry> {
    let exe = std::fs::canonicalize(exe).ok()?;
    for (i, dir) in dirs.all().enumerate() {
        let apps = dir.join("applications");
        let Ok(read) = std::fs::read_dir(&apps) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = read
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "desktop"))
            .collect();
        paths.sort();
        for path in paths {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Some(exec) = key(&text, "Exec") else {
                continue;
            };
            let Some(program) = program(&exec) else {
                continue;
            };
            if resolve(&program).is_some_and(|p| p == exe) {
                return Some(Entry {
                    id: path.file_name()?.to_string_lossy().into_owned(),
                    opens_files: opens_files(&text),
                    user: i == 0,
                    path,
                });
            }
        }
    }
    None
}

/// What `register` did, line by line.
pub type Report = Vec<String>;

/// Register the `.omx` type for the user, and make sure a launcher entry that
/// runs `exe` opens files; with `parquet`, make it the default for Parquet
/// files as well.
///
/// With `quiet`, as when the app starts, nothing is made that is not needed,
/// and no entry is made for a program no launcher entry runs, as one run
/// from a build directory.
pub fn register(dirs: &Dirs, exe: &Path, parquet: bool, quiet: bool) -> Result<Report, String> {
    let mut report = Report::new();
    let found = entry(dirs, exe);
    if quiet && found.is_none() {
        return Ok(report);
    }

    // The `.omx` type.
    if dirs.mime_xml().is_none() {
        let packages = dirs.home.join("mime/packages");
        let path = packages.join("omasheet.xml");
        std::fs::create_dir_all(&packages)
            .and_then(|()| std::fs::write(&path, MIME_XML))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        run(
            dirs,
            "update-mime-database",
            &[dirs.home.join("mime").as_os_str()],
        );
        report.push(format!("registered the .omx type in {}", path.display()));
    }

    // A launcher entry that opens files.
    let apps = dirs.home.join("applications");
    let id = match found {
        Some(entry) if entry.opens_files => entry.id,
        Some(entry) if entry.user && entry.id != OWN_ENTRY => {
            let text = std::fs::read_to_string(&entry.path)
                .map_err(|e| format!("cannot read {}: {e}", entry.path.display()))?;
            replace(&entry.path, &open_files(&text))?;
            run(dirs, "update-desktop-database", &[apps.as_os_str()]);
            report.push(format!("made {} open files", entry.path.display()));
            entry.id
        }
        // A system entry that does not open files, from an older package,
        // or none at all: a hidden entry of the user's own does.
        _ => {
            let path = apps.join(OWN_ENTRY);
            std::fs::create_dir_all(&apps)
                .map_err(|e| format!("cannot write {}: {e}", apps.display()))?;
            replace(&path, &own_entry(exe))?;
            run(dirs, "update-desktop-database", &[apps.as_os_str()]);
            report.push(format!("wrote {}", path.display()));
            OWN_ENTRY.to_string()
        }
    };

    // The defaults: Omasheet's own type always, Parquet when asked.
    let mut types = vec![OMX];
    if parquet {
        types.push(PARQUET);
    }
    for ty in types {
        if !dirs.tools {
            continue;
        }
        if query_default(ty).as_deref() == Some(id.as_str()) {
            continue;
        }
        if run(
            dirs,
            "xdg-mime",
            &["default".as_ref(), id.as_ref(), ty.as_ref()],
        ) {
            report.push(format!("{ty} opens with {id}"));
        } else if !quiet {
            return Err(format!(
                "could not make {id} the default for {ty}: is xdg-utils installed?"
            ));
        }
    }
    Ok(report)
}

/// Register quietly when the app starts, if an installed app needs it.
pub fn ensure() {
    if !cfg!(target_os = "linux") {
        return;
    }
    if let (Some(dirs), Ok(exe)) = (Dirs::from_env(), std::env::current_exe()) {
        let needed = match entry(&dirs, &exe) {
            Some(entry) => !entry.opens_files || dirs.mime_xml().is_none(),
            None => false,
        };
        if needed {
            let _ = register(&dirs, &exe, false, true);
        }
    }
}

/// What the desktop knows of Omasheet and its files.
pub fn status(dirs: &Dirs, exe: &Path) -> String {
    let mut out = String::new();
    let _ = match dirs.mime_xml() {
        Some(path) => writeln!(out, ".omx type:     {OMX}, from {}", path.display()),
        None => writeln!(out, ".omx type:     not registered"),
    };
    let _ = match entry(dirs, exe) {
        Some(e) => writeln!(
            out,
            "launcher:      {} ({})",
            e.path.display(),
            if e.opens_files {
                "opens files"
            } else {
                "does not open files"
            }
        ),
        None => writeln!(out, "launcher:      no entry runs {}", exe.display()),
    };
    for (name, ty) in [(".omx", OMX), (".parquet", PARQUET)] {
        let shown = query_default(ty).unwrap_or_else(|| "none".into());
        let _ = writeln!(out, "{name:<9} opens with {shown}");
    }
    out
}

/// The launcher entry the desktop opens files of `ty` with by default.
fn query_default(ty: &str) -> Option<String> {
    let out = Command::new("xdg-mime")
        .args(["query", "default", ty])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !id.is_empty()).then_some(id)
}

/// Run a desktop tool, if it is there; whether it worked.
fn run(dirs: &Dirs, program: &str, args: &[&std::ffi::OsStr]) -> bool {
    dirs.tools
        && Command::new(program)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
}

/// Write a file whole, so the desktop never reads half of one.
fn replace(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("desktop.tmp");
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// A hidden launcher entry that opens files with `exe`: it is not shown in
/// the launcher, only offered for files.
fn own_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Omasheet\n\
         Comment=Text-native spreadsheet\n\
         Exec={} %f\n\
         Icon=omasheet\n\
         Terminal=false\n\
         NoDisplay=true\n\
         MimeType={};\n\
         StartupWMClass=omasheet\n",
        quote(&exe.to_string_lossy()),
        OPENS.join(";"),
    )
}

/// Quote a path for `Exec=`, as the Desktop Entry specification has it.
fn quote(path: &str) -> String {
    if path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-+".contains(c))
    {
        return path.to_string();
    }
    let mut out = String::from("\"");
    for c in path.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// The lines of the `[Desktop Entry]` group, by index, and no other group's:
/// a `[Desktop Action ...]` has an `Exec=` of its own.
fn main_group(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut inside = false;
    text.lines().enumerate().filter(move |(_, line)| {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
            return false;
        }
        inside
    })
}

/// The value of `name` in the `[Desktop Entry]` group.
fn key(text: &str, name: &str) -> Option<String> {
    main_group(text).find_map(|(_, line)| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == name).then(|| v.trim().to_string())
    })
}

/// Whether an entry is given the file to open and says it opens `.omx` files.
fn opens_files(text: &str) -> bool {
    let codes = ["%f", "%F", "%u", "%U"];
    let exec = key(text, "Exec").unwrap_or_default();
    let mime = key(text, "MimeType").unwrap_or_default();
    exec.split_whitespace().any(|w| codes.contains(&w)) && mime.split(';').any(|t| t == OMX)
}

/// An entry, made to be given the file to open and to say what it opens.
fn open_files(text: &str) -> String {
    let codes = ["%f", "%F", "%u", "%U"];
    let lines: Vec<(usize, &str)> = main_group(text).collect();
    let mut out: Vec<String> = text.lines().map(str::to_string).collect();
    let mut last = None;
    let mut has_mime = false;
    for &(i, line) in &lines {
        if line.trim().is_empty() {
            continue;
        }
        last = Some(i);
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "Exec" if !v.split_whitespace().any(|w| codes.contains(&w)) => {
                out[i] = format!("Exec={} %f", v.trim());
            }
            "MimeType" => {
                has_mime = true;
                let mut types: Vec<&str> = v
                    .split(';')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .collect();
                for ty in OPENS {
                    if !types.contains(&ty) {
                        types.push(ty);
                    }
                }
                out[i] = format!("MimeType={};", types.join(";"));
            }
            _ => {}
        }
    }
    if !has_mime && let Some(i) = last {
        out.insert(i + 1, format!("MimeType={};", OPENS.join(";")));
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// The program an `Exec=` runs: its first word, unquoted.
fn program(exec: &str) -> Option<String> {
    let exec = exec.trim();
    if let Some(rest) = exec.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => out.push(chars.next()?),
                '"' => return Some(out),
                c => out.push(c),
            }
        }
        None
    } else {
        exec.split_whitespace().next().map(str::to_string)
    }
}

/// Where a program named in an `Exec=` is, as the shell would find it.
fn resolve(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        return std::fs::canonicalize(program).ok();
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
        .and_then(|p| std::fs::canonicalize(p).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STORE: &str = "[Desktop Entry]\nType=Application\nName=Omasheet\n\
        Exec=/opt/x/usr/bin/omasheet\nTryExec=/opt/x/usr/bin/omasheet\n\
        Terminal=false\n\n[Desktop Action New]\nExec=/opt/x/usr/bin/omasheet --new\n";

    #[test]
    fn an_entry_is_made_to_open_files() {
        let made = open_files(STORE);
        assert!(made.contains("Exec=/opt/x/usr/bin/omasheet %f\n"));
        assert!(made.contains("TryExec=/opt/x/usr/bin/omasheet\n"));
        assert!(made.contains("Terminal=false\nMimeType=application/x-omasheet;"));
        // Another group is left alone.
        assert!(made.contains("[Desktop Action New]\nExec=/opt/x/usr/bin/omasheet --new\n"));
        assert!(opens_files(&made));
        assert!(!opens_files(STORE));
        // Done twice, it is done once.
        assert_eq!(open_files(&made), made);
    }

    #[test]
    fn types_an_entry_has_are_kept() {
        let made = open_files("[Desktop Entry]\nExec=omasheet %F\nMimeType=text/csv;text/x-foo\n");
        assert!(made.contains("Exec=omasheet %F\n"));
        assert!(made.contains(&format!("MimeType=text/csv;text/x-foo;{OMX};{PARQUET};")));
    }

    #[test]
    fn the_program_of_an_exec() {
        assert_eq!(program("omasheet %f").as_deref(), Some("omasheet"));
        assert_eq!(program(r#""/a b/om\"x" %f"#).as_deref(), Some("/a b/om\"x"));
        assert_eq!(quote("/a b/$x"), r#""/a b/\$x""#);
        assert_eq!(quote("/usr/bin/omasheet"), "/usr/bin/omasheet");
    }

    #[test]
    fn the_entry_that_runs_this_program_is_found() {
        let root = std::env::temp_dir().join(format!("omasheet-filetypes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        let bin = root.join("bin/omasheet");
        std::fs::create_dir_all(home.join("applications")).unwrap();
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, "").unwrap();
        let desktop = home.join("applications/omastore-x-omasheet.desktop");
        std::fs::write(
            &desktop,
            STORE.replace("/opt/x/usr/bin/omasheet", &bin.to_string_lossy()),
        )
        .unwrap();
        std::fs::write(
            home.join("applications/other.desktop"),
            "[Desktop Entry]\nExec=/bin/true\n",
        )
        .unwrap();

        let dirs = Dirs {
            home: home.clone(),
            system: vec![root.join("none")],
            tools: false,
        };
        let found = entry(&dirs, &bin).unwrap();
        assert_eq!(found.id, "omastore-x-omasheet.desktop");
        assert!(found.user && !found.opens_files);
        assert!(entry(&dirs, Path::new("/bin/true")).is_none_or(|e| e.id == "other.desktop"));

        // Registering makes it open files and registers the type.
        let _ = register(&dirs, &bin, false, true);
        assert!(entry(&dirs, &bin).unwrap().opens_files);
        assert_eq!(
            std::fs::read_to_string(home.join("mime/packages/omasheet.xml")).unwrap(),
            MIME_XML
        );
        // A program no entry runs is left alone when quiet.
        let other = root.join("bin/other");
        std::fs::write(&other, "").unwrap();
        let _ = register(&dirs, &other, false, true);
        assert!(!home.join("applications").join(OWN_ENTRY).exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
