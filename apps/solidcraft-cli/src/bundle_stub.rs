//! The `solidcraft-cli` each desktop package installs beside the app.
//!
//! A package holds one copy of the engine: this small program starts the app's own executable as
//! the CLI (`SolidCraft --cli …`), so the package does not carry a second, nearly identical binary
//! (`packaging/*/package.*`). The CLI-only downloads and the Python client get the real CLI on
//! every platform.
//!
//! On Windows the app is a window program (no console of its own), so this launcher stays running:
//! it starts `solidcraft.exe --cli …` with the same standard input, output and error, lets Ctrl+C
//! reach the app (which attaches to this console; see `cli_console` in the app) instead of ending
//! this launcher first, and exits with the app's exit code. The app loads OpenGL only when its window draws with it (a delay-loaded import), so
//! this also works on Windows Server Core, which has no opengl32.dll.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use std::process::ExitCode;

/// The name this launcher is installed under, and the app's executable beside it. A SolidCat package
/// installs the same launcher as `solidcat-cli`, beside its own app: the name is all it needs to know.
#[cfg(unix)]
fn names(launcher: Option<&std::ffi::OsStr>) -> (&'static str, &'static str) {
    let mac = cfg!(target_os = "macos");
    if launcher.is_some_and(|name| name == "solidcat-cli") {
        ("solidcat-cli", if mac { "SolidCat" } else { "solidcat" })
    } else {
        ("solidcraft-cli", if mac { "SolidCraft" } else { "solidcraft" })
    }
}

/// The app's executable beside this program. `current_exe` can name the PATH symlink a package
/// installed rather than the launcher itself, so resolve the link first and then look beside the
/// real launcher; a direct launch from inside the package resolves to itself.
#[cfg(unix)]
fn app_beside(exe: Option<&std::path::Path>, app: &str) -> Option<std::path::PathBuf> {
    let app = exe?.parent()?.join(app);
    app.is_file().then_some(app)
}

#[cfg(unix)]
fn main() -> ExitCode {
    use std::io::Write as _;
    use std::os::unix::process::CommandExt as _;

    let exe = std::env::current_exe().ok().map(|exe| std::fs::canonicalize(&exe).unwrap_or(exe));
    let (own, app) = names(exe.as_deref().and_then(std::path::Path::file_name));
    let Some(app) = app_beside(exe.as_deref(), app) else {
        let edition = if own == "solidcat-cli" { "SolidCat" } else { "SolidCraft" };
        let _ = writeln!(std::io::stderr(), "{own}: {edition} is not beside this program ({app}); install the package again");
        return ExitCode::FAILURE;
    };
    // `exec` replaces this process, so the CLI keeps its standard input, output and signals.
    let error = std::process::Command::new(&app).arg("--cli").args(std::env::args_os().skip(1)).exec();
    let _ = writeln!(std::io::stderr(), "{own}: cannot start {}: {error}", app.display());
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    use std::io::Write as _;

    let app = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("solidcraft.exe"))).filter(|app| app.is_file());
    let Some(app) = app else {
        let _ = writeln!(std::io::stderr(), "solidcraft-cli: SolidCraft is not beside this program (solidcraft.exe); install SolidCraft again");
        return ExitCode::FAILURE;
    };
    // Ctrl+C reaches every program on the console. The app ends on it, as the real CLI does; this
    // launcher only notes it and waits, so it can pass the app's exit code on.
    let _ = signal_hook::flag::register(signal_hook::consts::SIGINT, std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
    let mut child = match std::process::Command::new(&app).arg("--cli").args(std::env::args_os().skip(1)).spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "solidcraft-cli: cannot start {}: {error}", app.display());
            return ExitCode::FAILURE;
        }
    };
    match child.wait() {
        // The app's own code, also an NTSTATUS such as STATUS_CONTROL_C_EXIT after Ctrl+C.
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "solidcraft-cli: lost {}: {error}", app.display());
            ExitCode::FAILURE
        }
    }
}

/// Other platforms build this bin for the workspace, but no package ships it there.
#[cfg(not(any(unix, windows)))]
fn main() -> ExitCode {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "solidcraft-cli: this launcher starts the SolidCraft app's CLI on Windows, macOS, Linux and FreeBSD");
    ExitCode::FAILURE
}
