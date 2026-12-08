use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

const HEADER: &str = "Signature: 8a477f597d28d172789f06886806bc55";
const PROMPT: &str = "? [y/N]";

fn exec<S: AsRef<OsStr>>(args: impl IntoIterator<Item = S>, stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cachedir"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn run(args: &[&str], dir: &Path, stdin: &str) -> Output {
    let mut all: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    all.push(dir.as_os_str());
    exec(all, stdin)
}

/// Temp dir with a CACHEDIR.TAG holding `content`, or none.
fn setup(content: Option<&str>) -> TempDir {
    let d = tempfile::tempdir().unwrap();
    if let Some(c) = content {
        fs::write(tag(d.path()), c).unwrap();
    }
    d
}

fn tag(dir: &Path) -> PathBuf {
    dir.join("CACHEDIR.TAG")
}

fn content(dir: &Path) -> Option<String> {
    fs::read_to_string(tag(dir)).ok()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn add_after_yes_creates_tag_and_shows_dir() {
    let d = setup(None);
    let out = run(&["-a"], d.path(), "y\n");
    assert!(out.status.success());
    let canonical = fs::canonicalize(d.path()).unwrap();
    assert!(stderr(&out).contains(&canonical.display().to_string()));
    assert!(stderr(&out).contains(PROMPT));
    assert!(content(d.path()).unwrap().starts_with(HEADER));
}

#[test]
fn add_declined_or_eof_does_nothing() {
    for answer in ["n\n", ""] {
        let d = setup(None);
        let out = run(&["-a"], d.path(), answer);
        assert_eq!(out.status.code(), Some(1), "{answer:?}");
        assert_eq!(content(d.path()), None, "{answer:?}");
    }
}

#[test]
fn force_flag_forms_skip_confirmation() {
    for args in [
        &["-af"][..],
        &["-f", "-a"],
        &["-a", "-f"],
        &["--add", "--force"],
    ] {
        let d = setup(None);
        let out = run(args, d.path(), "");
        assert!(out.status.success(), "{args:?}");
        assert!(!stderr(&out).contains(PROMPT), "{args:?}");
        assert!(content(d.path()).is_some(), "{args:?}");
    }
}

#[test]
fn add_leaves_existing_valid_tag_untouched() {
    let original = format!("{HEADER}\n# custom comment\n");
    let d = setup(Some(&original));
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    File::options()
        .write(true)
        .open(tag(d.path()))
        .unwrap()
        .set_modified(old)
        .unwrap();

    assert!(run(&["-af"], d.path(), "").status.success());
    assert_eq!(
        fs::metadata(tag(d.path())).unwrap().modified().unwrap(),
        old
    );
    assert_eq!(content(d.path()).unwrap(), original);
}

#[test]
fn add_replaces_invalid_tag() {
    let d = setup(Some("garbage"));
    let out = run(&["-a"], d.path(), "y\n");
    assert!(out.status.success());
    assert!(stderr(&out).contains(PROMPT));
    assert!(content(d.path()).unwrap().starts_with(HEADER));
}

#[test]
fn delete_asks_then_removes_valid_or_invalid_tag() {
    for existing in [HEADER, "garbage"] {
        let d = setup(Some(existing));
        let out = run(&["-d"], d.path(), "n\n");
        assert_eq!(out.status.code(), Some(1), "{existing}");
        assert!(stderr(&out).contains(PROMPT), "{existing}");
        assert!(content(d.path()).is_some(), "{existing}");

        assert!(
            run(&["-d"], d.path(), "yes\n").status.success(),
            "{existing}"
        );
        assert_eq!(content(d.path()), None, "{existing}");
    }
}

#[test]
fn delete_force_then_nothing_left_to_delete() {
    let d = setup(Some(HEADER));
    assert!(run(&["-df"], d.path(), "").status.success());
    assert_eq!(content(d.path()), None);

    let out = run(&["-d"], d.path(), "");
    assert!(out.status.success());
    assert!(!stderr(&out).contains(PROMPT));
}

#[test]
fn validate_reports_state_via_exit_code() {
    for (existing, code) in [(None, 1), (Some("nope"), 1), (Some(HEADER), 0)] {
        let d = setup(existing);
        let out = run(&["-v"], d.path(), "");
        assert_eq!(out.status.code(), Some(code), "{existing:?}");
        assert!(!stderr(&out).contains(PROMPT), "{existing:?}");
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn validate_prints_state() {
    for (existing, msg) in [
        (None, ": no CACHEDIR.TAG\n"),
        (Some("nope"), ": invalid CACHEDIR.TAG\n"),
        (Some(HEADER), ": valid CACHEDIR.TAG\n"),
    ] {
        let d = setup(existing);
        assert!(
            stdout(&run(&["-v"], d.path(), "")).ends_with(msg),
            "{existing:?}"
        );
    }
}

#[test]
fn missing_directory_is_a_runtime_error() {
    let d = setup(None);
    let missing = d.path().join("nope");
    for args in [&["-af"][..], &["-df"], &["-v"]] {
        let out = run(args, &missing, "");
        assert_eq!(out.status.code(), Some(3), "{args:?}");
        assert!(stdout(&out).is_empty(), "{args:?}");
    }
    assert!(!missing.exists());
}

#[test]
fn file_as_dir_is_a_runtime_error() {
    let d = setup(None);
    let file = d.path().join("file");
    fs::write(&file, "").unwrap();
    for args in [&["-af"][..], &["-df"], &["-v"]] {
        assert_eq!(run(args, &file, "").status.code(), Some(3), "{args:?}");
    }
}

#[test]
fn replace_leaves_no_temp_files() {
    let d = setup(Some("garbage"));
    assert!(run(&["-af"], d.path(), "").status.success());
    let names: Vec<_> = fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["CACHEDIR.TAG"]);
}

#[cfg(unix)]
#[test]
fn added_tag_has_plain_file_mode() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode();
    let d = setup(None);
    assert!(run(&["-af"], d.path(), "").status.success());
    let plain = d.path().join("plain");
    fs::write(&plain, "").unwrap();
    assert_eq!(mode(&tag(d.path())), mode(&plain));
}

#[cfg(unix)]
#[test]
fn permission_denied_is_a_runtime_error() {
    use std::os::unix::fs::PermissionsExt;
    let d = setup(None);
    fs::set_permissions(d.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let out = run(&["-af"], d.path(), "");
    fs::set_permissions(d.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert!(stderr(&out).contains("ermission denied"));
}

#[test]
fn usage_errors() {
    let d = setup(None);
    for args in [&[][..], &["-a", "-d"], &["-V"]] {
        assert_eq!(run(args, d.path(), "").status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn help_shows_version_without_version_flag() {
    let out = exec(["-h"], "");
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.starts_with(&format!("cachedir {}\n", env!("CARGO_PKG_VERSION"))));
    assert!(!help.contains("--version"));
}
