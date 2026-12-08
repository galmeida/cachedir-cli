//! `cachedir` — create, remove or validate `CACHEDIR.TAG` files as defined by the
//! Cache Directory Tagging Specification (<https://bford.info/cachedir/>).

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{fmt, fs};

use cachedir::TagState;
use clap::{ArgAction, ArgGroup, Parser};

const TAG_FILE: &str = "CACHEDIR.TAG";
const ACTIONS: &str = "Actions (mutually exclusive)";

#[derive(Parser)]
#[command(
    name = "cachedir",
    version,
    about = "Create, remove or validate CACHEDIR.TAG files",
    disable_help_flag = true,
    disable_version_flag = true,
    override_usage = "cachedir [-f] <-a|-d|-v> <DIR>\n       cachedir -h",
    help_template = "{name} {version}\n{about}\n\n{usage-heading} {usage}\n\n{all-args}{after-help}",
    after_help = "Exit status: 0 success or valid tag, \
                  1 declined or no valid tag (-v), \
                  2 usage error, \
                  3 runtime error."
)]
#[command(group(ArgGroup::new("action").required(true).args(["add", "delete", "validate"])))]
struct Cli {
    /// Add a CACHEDIR.TAG to DIR
    #[arg(short = 'a', long, help_heading = ACTIONS)]
    add: bool,

    /// Delete the CACHEDIR.TAG from DIR
    #[arg(short = 'd', long, help_heading = ACTIONS)]
    delete: bool,

    /// Check whether DIR contains a valid CACHEDIR.TAG
    #[arg(short = 'v', long, help_heading = ACTIONS)]
    validate: bool,

    /// Print help
    #[arg(short = 'h', long, action = ArgAction::Help, help_heading = ACTIONS)]
    help: Option<bool>,

    /// Do not ask for confirmation (-a, -d)
    #[arg(short = 'f', long, help_heading = "Options")]
    force: bool,

    /// Target directory
    dir: PathBuf,
}

/// Usage errors exit with 2 via clap.
const EXIT_RUNTIME_ERROR: u8 = 3;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("cachedir: {}: {e}", cli.dir.display());
            ExitCode::from(EXIT_RUNTIME_ERROR)
        }
    }
}

fn run(cli: &Cli) -> io::Result<ExitCode> {
    let state = cachedir::get_tag_state(&cli.dir)?;
    let dir = display_dir(&cli.dir);

    if cli.add {
        add(cli, &dir, state)
    } else if cli.delete {
        delete(cli, &dir, state)
    } else {
        Ok(validate(&dir, state))
    }
}

fn validate(dir: &str, state: TagState) -> ExitCode {
    let (msg, code) = match state {
        TagState::Present => ("valid", ExitCode::SUCCESS),
        TagState::Absent => ("no", ExitCode::FAILURE),
        TagState::WrongHeader => ("invalid", ExitCode::FAILURE),
    };
    println!("{dir}: {msg} {TAG_FILE}");
    code
}

fn add(cli: &Cli, dir: &str, state: TagState) -> io::Result<ExitCode> {
    let yes = match state {
        TagState::Present => {
            println!("{dir}: already has a valid {TAG_FILE}, nothing to do");
            return Ok(ExitCode::SUCCESS);
        }
        TagState::Absent => confirm(cli.force, format_args!("Add {TAG_FILE} to {dir}?"))?,
        TagState::WrongHeader => confirm(
            cli.force,
            format_args!("{dir} has an invalid {TAG_FILE}. Replace it with a valid one?"),
        )?,
    };
    if !yes {
        return Ok(ExitCode::FAILURE);
    }
    write_tag(&cli.dir)?;
    println!("{dir}: added {TAG_FILE}");
    Ok(ExitCode::SUCCESS)
}

fn delete(cli: &Cli, dir: &str, state: TagState) -> io::Result<ExitCode> {
    let yes = match state {
        TagState::Absent => {
            println!("{dir}: no {TAG_FILE}, nothing to do");
            return Ok(ExitCode::SUCCESS);
        }
        TagState::Present => confirm(cli.force, format_args!("Remove {TAG_FILE} from {dir}?"))?,
        TagState::WrongHeader => confirm(
            cli.force,
            format_args!("{dir} has an invalid {TAG_FILE} (wrong signature). Remove it anyway?"),
        )?,
    };
    if !yes {
        return Ok(ExitCode::FAILURE);
    }
    fs::remove_file(cli.dir.join(TAG_FILE))?;
    println!("{dir}: removed {TAG_FILE}");
    Ok(ExitCode::SUCCESS)
}

fn write_tag(dir: &Path) -> io::Result<()> {
    let mut builder = tempfile::Builder::new();
    // Same mode as a plain file create (0666 minus umask), not tempfile's 0600.
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
    let mut tmp = builder.tempfile_in(dir)?;
    tmp.write_all(cachedir::HEADER)?;
    tmp.persist(dir.join(TAG_FILE))?;
    Ok(())
}

fn display_dir(dir: &Path) -> String {
    fs::canonicalize(dir)
        .unwrap_or_else(|_| dir.to_path_buf())
        .display()
        .to_string()
}

fn confirm(force: bool, prompt: fmt::Arguments) -> io::Result<bool> {
    if force {
        return Ok(true);
    }
    let mut stderr = io::stderr().lock();
    write!(stderr, "{prompt} [y/N] ")?;
    stderr.flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    let yes = matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes");
    if !yes {
        eprintln!("Aborted.");
    }
    Ok(yes)
}
