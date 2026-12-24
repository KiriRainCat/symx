use {
    anyhow::Result,
    self_update::{Release, backends::github, check_interval::UpdateCheckGuard},
    std::{
        env, fs,
        io::{self, IsTerminal, Write},
        path::PathBuf,
        time::Duration,
    },
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn interactive() -> bool {
    const AUTOMATION: &[&str] = &[
        "CI",
        "AI_AGENT",
        "CODEX_THREAD_ID",
        "CODEX_SANDBOX",
        "CLAUDECODE",
        "CURSOR_AGENT",
        "CURSOR_TRACE_ID",
        "GEMINI_CLI",
        "OPENCODE_CLIENT",
    ];
    io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && io::stderr().is_terminal()
        && !AUTOMATION.iter().any(|key| env::var_os(key).is_some())
}

fn cache_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env::home_dir().map(|home| home.join("Library/Caches"))
    } else {
        env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .or_else(|| env::home_dir().map(|home| home.join(".cache")))
    }
}

fn updater() -> github::UpdateBuilder {
    let mut builder = github::Update::configure();
    builder.repo_owner("KiriRainCat").repo_name("symx").bin_name("symx").current_version(VERSION).show_output(false).no_confirm(true);
    builder
}

// Use the same stable release for both the reminder and the explicit upgrade.
fn latest(builder: &github::UpdateBuilder) -> Result<Option<Release>> {
    let releases = builder.build()?.get_latest_release()?;
    if releases.is_update_available()? {
        return Ok(releases.into_iter().next());
    }
    Ok(None)
}

/// Best-effort reminder after an interactive query or version request.
pub(super) fn check() -> Result<()> {
    if cfg!(debug_assertions) || !interactive() {
        return Ok(());
    }

    let Some(cache) = cache_dir() else {
        return Ok(());
    };

    let dir = cache.join("symx");
    let guard = UpdateCheckGuard::new(dir.join("update-check"), Duration::from_secs(24 * 60 * 60));
    if !guard.should_check()? {
        return Ok(());
    }

    // Throttle failed attempts too, especially when offline.
    fs::create_dir_all(dir)?;
    guard.record_check()?;

    let mut builder = updater();
    if let Some(release) = latest(builder.timeout(Duration::from_secs(1)).retries(0))?
        && release.has_target_asset(self_update::get_target())
    {
        eprintln!("Update available: {VERSION} → {}. Run `symx upgrade` to upgrade.", release.version());
    }

    Ok(())
}

pub(super) fn run() -> Result<bool> {
    eprintln!("Checking for updates...");
    let mut builder = updater();

    if let Some(release) = latest(&builder)? {
        eprintln!("Downloading symx v{}...", release.version());
        let status = builder.release_tag(format!("v{}", release.version())).build()?.update()?;
        writeln!(io::stdout(), "Upgraded symx {VERSION} → {}", status.version())?;
    } else {
        writeln!(io::stdout(), "symx {VERSION} is up to date.")?;
    }

    Ok(true)
}
