mod convert;
mod gui;
mod integrate;
mod preset;
mod tools;

use clap::{Parser, Subcommand};
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use serde_json::json;
use std::collections::VecDeque;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// No desktop notifications: run from a terminal or with `--json` (scripts, agents).
static QUIET: AtomicBool = AtomicBool::new(false);

/// Convert and compress files from your file manager's context menu.
/// Without a command, opens the settings window.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Print JSON on stdout (list, convert, errors), for scripts and agents.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Convert files with a preset, or to a file type with default settings.
    Convert {
        #[arg(long, alias = "conversion-preset", required_unless_present = "to")]
        preset: Option<String>,
        /// Output type (mp4, mp3, jpg, pdf, …) with default settings, instead of a preset.
        #[arg(long, conflicts_with = "preset", value_parser = parse_output)]
        to: Option<preset::Output>,
        /// Write the converted files into this folder instead of the preset's location.
        #[arg(long, short)]
        output_dir: Option<PathBuf>,
        /// Files converted at the same time (default: `max_simultaneous` from presets.toml).
        #[arg(long, short)]
        jobs: Option<usize>,
        /// Print the files that would be written, without converting.
        #[arg(long)]
        dry_run: bool,
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// List presets (only those accepting every given file, if any).
    List { files: Vec<PathBuf> },
    /// Report missing converters and how to install them; fails if a required one is missing.
    Check,
    /// Ask which preset to use (macOS Finder Quick Action entry point), then convert.
    Pick {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Add the context menu entries to the file manager.
    Install {
        /// Default presets for all users (Linux packages, as root).
        #[arg(long, hide = true)]
        system: bool,
    },
    /// Remove the context menu entries.
    Uninstall {
        #[arg(long, hide = true)]
        system: bool,
    },
    /// Print the presets file path (created with the defaults if missing).
    Config,
    /// Open the settings window (presets, context menu entries, conversion options).
    Settings {
        /// Ignored: file managers pass the selected files to the "Configure presets…" entry.
        #[arg(hide = true)]
        files: Vec<PathBuf>,
    },
}

fn parse_output(s: &str) -> Result<preset::Output, String> {
    let all = preset::Output::ALL;
    all.into_iter()
        .find(|o| o.ext().eq_ignore_ascii_case(s.trim_start_matches('.')))
        .ok_or_else(|| format!("expected one of: {}", all.map(|o| o.ext()).join(", ")))
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    QUIET.store(cli.json || from_shell(), Ordering::Relaxed);
    match run(cli.cmd.unwrap_or(Cmd::Settings { files: vec![] }), cli.json) {
        Ok(code) => code,
        Err(e) => {
            if cli.json {
                println!("{}", json!({ "error": e }));
            } else {
                eprintln!("error: {e}");
            }
            notify("File Converter", &e);
            ExitCode::FAILURE
        }
    }
}

fn run(cmd: Cmd, json: bool) -> Result<ExitCode, String> {
    let print = |msg: String| {
        println!("{msg}");
        ExitCode::SUCCESS
    };
    // Before loading presets: package scripts run as root and must not create root's presets file.
    match cmd {
        Cmd::Install { system: true } => return integrate::install_system().map(print),
        Cmd::Uninstall { system: true } => return integrate::uninstall_system().map(print),
        _ => {}
    }
    let cfg = preset::load()?;
    match cmd {
        Cmd::Convert { preset, to, output_dir, jobs, dry_run, files } => {
            let adhoc;
            let p = match (preset, to) {
                (Some(name), _) => cfg
                    .presets
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(&name))
                    .ok_or_else(|| format!("no preset named '{name}' (see `file-converter list`)"))?,
                (None, Some(output)) => {
                    adhoc = preset::adhoc(output);
                    &adhoc
                }
                (None, None) => unreachable!("clap requires --preset or --to"),
            };
            if dry_run {
                return Ok(preview(p, &files, output_dir.as_deref(), json));
            }
            Ok(convert_all(p, files, output_dir.as_deref(), jobs.unwrap_or(cfg.max_simultaneous), json))
        }
        Cmd::List { files } => {
            let matching = cfg.presets.iter().filter(|p| files.iter().all(|f| p.accepts(f)));
            if json {
                let list: Vec<_> =
                    matching.map(|p| json!({ "name": p.name, "output": p.output, "inputs": p.inputs })).collect();
                println!("{}", serde_json::Value::from(list));
            } else {
                for p in matching {
                    println!("{}", p.name);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Pick { files } => {
            let mut names: Vec<&str> =
                cfg.presets.iter().filter(|p| files.iter().all(|f| p.accepts(f))).map(|p| p.name.as_str()).collect();
            names.push(integrate::SETTINGS_LABEL);
            let Some(name) = integrate::choose(&names, files.len())? else {
                return Ok(ExitCode::SUCCESS);
            };
            if name == integrate::SETTINGS_LABEL {
                return gui::run().map(|_| ExitCode::SUCCESS);
            }
            let p = cfg.presets.iter().find(|p| p.name == name).unwrap();
            Ok(convert_all(p, files, None, cfg.max_simultaneous, json))
        }
        Cmd::Install { .. } => integrate::install(&cfg.presets).map(|mut msg| {
            let missing: Vec<String> = tools::missing().iter().map(|(t, why)| format!("{t} ({why})")).collect();
            if !missing.is_empty() {
                msg +=
                    &format!("\nNot installed: {}\nInstall them with: {}", missing.join(", "), tools::install_hint());
            }
            print(msg)
        }),
        Cmd::Check => {
            let missing = tools::missing();
            let required = missing.iter().any(|(t, _)| *t != "LibreOffice"); // only needed for Office files
            if json {
                let list: Vec<_> = missing
                    .iter()
                    .map(|(t, why)| json!({ "tool": t, "needed_for": why, "optional": *t == "LibreOffice" }))
                    .collect();
                println!("{}", json!({ "ok": !required, "missing": list, "install": tools::install_hint() }));
            } else if missing.is_empty() {
                println!("All converters are installed.");
            } else {
                for (t, why) in &missing {
                    println!("missing: {t} ({why})");
                }
                println!("Install them with: {}", tools::install_hint());
            }
            Ok(if required { ExitCode::FAILURE } else { ExitCode::SUCCESS })
        }
        Cmd::Uninstall { .. } => integrate::uninstall().map(print),
        Cmd::Config => {
            println!("{}", preset::config_path().display());
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Settings { .. } => {
            hide_console();
            gui::run().map(|_| ExitCode::SUCCESS)
        }
    }
}

/// `convert --dry-run`: the planned output of each file; nothing is written.
// shortcut: inputs sharing an output name (a.mov, a.avi → a.mp4) all show it; the real run numbers them `a (2).mp4`.
fn preview(p: &preset::Preset, files: &[PathBuf], out_dir: Option<&std::path::Path>, json: bool) -> ExitCode {
    let plans: Vec<_> = files.iter().map(|f| (f, convert::plan(f, p, out_dir))).collect();
    let ok = plans.iter().all(|(_, r)| r.is_ok());
    if json {
        let items: Vec<_> = plans
            .iter()
            .map(|(file, res)| match res {
                Ok((_, out, paged)) => json!({
                    "input": file.display().to_string(),
                    "outputs": [out.display().to_string()],
                    "paged": paged,
                }),
                Err(e) => json!({ "input": file.display().to_string(), "error": e }),
            })
            .collect();
        println!("{}", json!({ "preset": p.name, "ok": ok, "dry_run": true, "results": items }));
    } else {
        for (file, res) in &plans {
            match res {
                Ok((_, out, paged)) => {
                    println!("{}", out.display());
                    if *paged {
                        eprintln!("  (one file per page: name-1.png, name-2.png, …)");
                    }
                }
                Err(e) => eprintln!("FAIL {}: {e}", file.display()),
            }
        }
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The settings window needs no console; on Windows a console-subsystem exe always gets one.
fn hide_console() {
    #[cfg(windows)]
    {
        extern "system" {
            fn FreeConsole() -> i32;
        }
        // SAFETY: plain kernel32 call without arguments.
        unsafe { FreeConsole() };
    }
}

/// Started from a shell rather than the file manager.
fn from_shell() -> bool {
    let tty = std::io::stdout().is_terminal() || std::io::stderr().is_terminal();
    #[cfg(windows)]
    {
        extern "system" {
            fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
        }
        let mut ids = [0u32; 2];
        // Explorer gives a console-subsystem exe a console of its own; a shell shares its console.
        // SAFETY: the buffer holds `count` entries.
        tty && unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 2) } > 1
    }
    #[cfg(not(windows))]
    tty
}

fn convert_all(
    p: &preset::Preset,
    files: Vec<PathBuf>,
    out_dir: Option<&std::path::Path>,
    max: usize,
    json: bool,
) -> ExitCode {
    notify("File Converter", &format!("Converting {} file(s): {}", files.len(), p.name));
    let multi = MultiProgress::new();
    let style = ProgressStyle::with_template("{prefix:30!} [{bar:30}] {pos:>3}% {msg}").unwrap().progress_chars("=> ");
    let queue: Mutex<VecDeque<(usize, PathBuf, ProgressBar)>> = Mutex::new(
        files
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let bar = multi.add(ProgressBar::new(100).with_style(style.clone()));
                bar.set_prefix(f.file_name().unwrap_or_default().to_string_lossy().into_owned());
                bar.set_message("waiting");
                (i, f.clone(), bar)
            })
            .collect(),
    );
    let results = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..max.clamp(1, files.len()) {
            s.spawn(|| loop {
                let Some((i, file, bar)) = queue.lock().unwrap().pop_front() else { break };
                let res = convert::convert(&file, p, out_dir, &bar);
                match &res {
                    Ok(_) => bar.finish_with_message("done"),
                    Err(_) => bar.abandon_with_message("failed"),
                }
                results.lock().unwrap().push((i, file, res));
            });
        }
    });

    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(i, ..)| *i); // report in argument order, not completion order
    let failed: Vec<_> = results.iter().filter(|(_, _, r)| r.is_err()).collect();
    if json {
        let items: Vec<_> = results
            .iter()
            .map(|(_, file, res)| match res {
                Ok(outs) => json!({
                    "input": file.display().to_string(),
                    "outputs": outs.iter().map(|o| o.display().to_string()).collect::<Vec<_>>(),
                }),
                Err(e) => json!({ "input": file.display().to_string(), "error": e }),
            })
            .collect();
        println!("{}", json!({ "preset": p.name, "ok": failed.is_empty(), "results": items }));
    } else {
        // Produced files on stdout (one per line, pipeable); failures on stderr.
        for (_, file, res) in &results {
            match res {
                Ok(outs) => outs.iter().for_each(|o| println!("{}", o.display())),
                Err(e) => eprintln!("FAIL {}: {e}", file.display()),
            }
        }
    }
    if failed.is_empty() {
        notify("File Converter", &format!("{} file(s) converted: {}", results.len(), p.name));
        ExitCode::SUCCESS
    } else {
        let (_, file, err) = failed[0];
        let first = format!("{}: {}", file.display(), err.as_ref().unwrap_err());
        notify(&format!("File Converter: {} of {} failed", failed.len(), results.len()), &first);
        ExitCode::FAILURE
    }
}

/// Desktop notification; failures are ignored (no notification daemon, headless, ...).
fn notify(summary: &str, body: &str) {
    if QUIET.load(Ordering::Relaxed) {
        return;
    }
    let body: String = body.chars().take(400).collect();
    #[cfg(target_os = "macos")]
    {
        let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!("display notification \"{}\" with title \"{}\"", q(&body), q(summary));
        let _ = std::process::Command::new("osascript").args(["-e", &script]).output();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = notify_rust::Notification::new().summary(summary).body(&body).appname("File Converter").show();
    }
}

#[cfg(test)]
#[test]
fn settings_accepts_file_manager_args() {
    // Dolphin appends the selected files to "Configure presets…"; rejecting them meant no window.
    let cli = Cli::try_parse_from(["file-converter", "settings", "/a b.png", "/c.png"]).unwrap();
    assert!(matches!(cli.cmd, Some(Cmd::Settings { .. })));
    assert!(Cli::try_parse_from(["file-converter", "settings"]).is_ok());
}
