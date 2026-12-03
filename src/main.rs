//! SigmaOS-makechrootpkg — clean-chroot package build planner.
//!
//! Usage:
//!   sigmaos-makechrootpkg <chroot> <build-dir> [options]
//!
//! Options:
//!   --pkg <name>        Package to pre-install in the chroot (repeatable)
//!   --mount <src>:<dst>[:ro]  Extra bind mount (repeatable)
//!   --makepkg-arg <arg> Extra makepkg argument (repeatable)
//!   --source-date-epoch <n>  Reproducible-build timestamp
//!   --script            Emit a runnable shell script instead of a plan
//!   --execute           Run the generated script (requires root)
//!
//! Default output is a dry-run plan: bind mounts, in-chroot commands,
//! and environment. Nothing is mounted or executed without --execute.

use sigmaos_makechrootpkg as mc;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: sigmaos-makechrootpkg <chroot> <build-dir> [--pkg n] [--mount s:d[:ro]] [--makepkg-arg a] [--source-date-epoch n] [--script|--execute]";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("sigmaos-makechrootpkg: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        return Err(USAGE.into());
    }
    let chroot = PathBuf::from(&args[0]);
    let build_dir = PathBuf::from(&args[1]);

    let mut spec = mc::ChrootSpec::new(&chroot, &build_dir);
    let mut script_mode = false;
    let mut execute = false;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--pkg" => {
                i += 1;
                spec.packages.push(args.get(i).ok_or(USAGE)?.clone());
            }
            "--mount" => {
                i += 1;
                let spec_str = args.get(i).ok_or(USAGE)?;
                let parts: Vec<&str> = spec_str.split(':').collect();
                if parts.len() < 2 || parts.len() > 3 {
                    return Err(format!("--mount expects src:dst[:ro], got {spec_str}"));
                }
                spec.extra_mounts.push(mc::BindMount {
                    source: PathBuf::from(parts[0]),
                    target: chroot.join(parts[1].trim_start_matches('/')),
                    read_only: parts.get(2) == Some(&"ro"),
                });
            }
            "--makepkg-arg" => {
                i += 1;
                spec.makepkg_args.push(args.get(i).ok_or(USAGE)?.clone());
            }
            "--source-date-epoch" => {
                i += 1;
                spec.source_date_epoch = Some(
                    args.get(i)
                        .ok_or(USAGE)?
                        .parse()
                        .map_err(|_| "--source-date-epoch must be an integer".to_string())?,
                );
            }
            "--script" => script_mode = true,
            "--execute" => execute = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            other => return Err(format!("unknown option: {other}\n{USAGE}")),
        }
        i += 1;
    }

    mc::validate(&spec).map_err(|e| e.to_string())?;

    if script_mode || execute {
        // Emit a POSIX script: bind mounts, chroot commands, unmounts.
        let mut s = String::from("#!/bin/sh\nset -eu\n\n");
        for m in mc::mount_plan(&spec) {
            let flag = if m.read_only {
                " -o bind,ro"
            } else {
                " -o bind"
            };
            s.push_str(&format!(
                "mount --make-rprivate / 2>/dev/null || true\nmkdir -p '{}'\nmount -t none{flag} '{}' '{}'\n",
                m.target.display(),
                m.source.display(),
                m.target.display()
            ));
        }
        for (desc, argv) in mc::command_plan(&spec) {
            s.push_str(&format!("# {}\n", desc));
            let inner: Vec<String> = argv
                .iter()
                .map(|a| format!("'{}'", a.replace('\'', "'\\''")))
                .collect();
            // argv[0] is the command; run it from the bind-mounted
            // build dir inside the chroot.
            s.push_str(&format!(
                "chroot '{}' /bin/sh -c 'cd /build && exec \"$@\"' sigmaos-makechrootpkg {}\n\n",
                spec.chroot.display(),
                inner.join(" ")
            ));
        }
        for target in mc::unmount_plan(&spec) {
            s.push_str(&format!("umount '{}' || true\n", target.display()));
        }
        if execute {
            use std::io::Write;
            use std::process::{Command, Stdio};
            let mut child = Command::new("sh")
                .arg("-c")
                .arg(&s)
                .stdin(Stdio::null())
                .spawn()
                .map_err(|e| format!("spawn sh: {e}"))?;
            let status = child.wait().map_err(|e| e.to_string())?;
            std::io::stderr().flush().ok();
            if !status.success() {
                return Err(format!("chroot build script exited {status}"));
            }
        } else {
            print!("{s}");
        }
        return Ok(());
    }

    print!("{}", mc::plan_summary(&spec));
    eprintln!("\n(dry run — --script emits a runnable script, --execute runs it; requires root)");
    Ok(())
}
