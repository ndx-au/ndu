use ndx_dev_utils::updater::home_dir;
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::{env, fmt};

const PATH_MARKER: &str = "# NDU user-local command path";
const POSIX_PATH: &str = r#"case ":$PATH:" in
  *":$HOME/.local/bin:"*) ;;
  *) export PATH="$HOME/.local/bin:$PATH" ;;
esac
"#;
const FISH_PATH: &str = r#"if not contains -- "$HOME/.local/bin" $PATH
    set -gx PATH "$HOME/.local/bin" $PATH
end
"#;

pub fn offer_path() -> Result<(), String> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Ok(());
    }
    let home = home_dir()?;
    let bin = home.join(".local/bin");
    if env::var_os("PATH").is_some_and(|path| env::split_paths(&path).any(|dir| dir == bin)) {
        return Ok(());
    }
    let Ok(mut tty) = OpenOptions::new().read(true).write(true).open("/dev/tty") else {
        return Ok(());
    };
    let shell = env::var_os("SHELL");
    let Some((profile, script)) = profile(&home, shell.as_deref()) else {
        return terminal_message(
            tty,
            format_args!(
                "Add {} to PATH in your shell startup configuration.\n",
                bin.display()
            ),
        );
    };

    let already_configured = || {
        format!(
            "Open a new login shell to load the PATH settings in {}.\n",
            profile.display()
        )
    };
    if config_text(&profile)?.is_some_and(|text| text.lines().any(|line| line == PATH_MARKER)) {
        return terminal_message(tty, format_args!("{}", already_configured()));
    }

    write!(
        tty,
        "Add {} to PATH in {}? [y/N] ",
        bin.display(),
        profile.display()
    )
    .and_then(|()| tty.flush())
    .map_err(|error| format!("Cannot prompt for PATH preferences: {error}"))?;
    let mut answer = String::new();
    io::BufReader::new(&mut tty)
        .read_line(&mut answer)
        .map_err(|error| format!("Cannot read PATH preference: {error}"))?;
    if matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        write_profile(&profile, script)?;
        terminal_message(tty, format_args!("{}", already_configured()))?;
    }
    Ok(())
}

fn terminal_message(mut tty: fs::File, message: fmt::Arguments<'_>) -> Result<(), String> {
    tty.write_fmt(message)
        .map_err(|error| format!("Cannot write PATH guidance: {error}"))
}

fn profile(home: &Path, shell: Option<&OsStr>) -> Option<(PathBuf, &'static str)> {
    match Path::new(shell?).file_name()?.to_str()? {
        "bash" => {
            let path = [".bash_profile", ".bash_login", ".profile"]
                .into_iter()
                .map(|name| home.join(name))
                .find(|path| fs::symlink_metadata(path).is_ok())
                .unwrap_or_else(|| home.join(".profile"));
            Some((path, POSIX_PATH))
        }
        "zsh" => {
            let directory = env::var_os("ZDOTDIR")
                .map(PathBuf::from)
                .filter(|directory| directory.is_absolute())
                .unwrap_or_else(|| home.to_path_buf());
            Some((directory.join(".zprofile"), POSIX_PATH))
        }
        "sh" | "dash" => Some((home.join(".profile"), POSIX_PATH)),
        "fish" => {
            let config = env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|directory| directory.is_absolute())
                .unwrap_or_else(|| home.join(".config"));
            Some((config.join("fish/config.fish"), FISH_PATH))
        }
        _ => None,
    }
}

fn config_text(path: &Path) -> Result<Option<String>, String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path);
    let file = match file {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Cannot inspect {}: {error}", path.display())),
    };
    read_profile(&file)
        .map(Some)
        .map_err(|error| format!("Cannot inspect {}: {error}", path.display()))
}

fn read_profile(mut file: &fs::File) -> io::Result<String> {
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("expected a regular shell profile"));
    }
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(text)
}

fn write_profile(path: &Path, script: &str) -> Result<(), String> {
    let result = (|| -> io::Result<()> {
        fs::create_dir_all(path.parent().expect("profile has a parent"))?;
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        file.lock()?;
        if !read_profile(&file)?.lines().any(|line| line == PATH_MARKER) {
            file.write_all(format!("\n{PATH_MARKER}\n{script}").as_bytes())?;
        }
        Ok(())
    })();
    result.map_err(|error| format!("Cannot update {}: {error}", path.display()))
}
