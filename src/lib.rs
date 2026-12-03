//! SigmaOS-makechrootpkg — clean-chroot package builder.
//!
//! Plans and validates building a PKGBUILD inside an isolated chroot:
//! chroot spec, ordered bind-mount plan with reverse-order cleanup,
//! dependency install + makepkg command construction, and reproducible
//! build environment (SOURCE_DATE_EPOCH). Inspired by chroot-based
//! build isolation for reproducible, contamination-free packages.

#![forbid(unsafe_code)]

use std::path::PathBuf;

/// Errors in chroot build planning.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ChrootError {
    #[error("chroot path '{0}' must be absolute")]
    RelativeChroot(PathBuf),
    #[error("chroot path '{0}' does not exist")]
    MissingChroot(PathBuf),
    #[error("chroot path '{0}' is not a directory")]
    NotDir(PathBuf),
    #[error("invalid package name '{0}'")]
    BadPkgName(String),
    #[error("bind mount source '{0}' does not exist")]
    MissingMountSource(PathBuf),
    #[error("PKGBUILD not found at '{0}'")]
    MissingPkgbuild(PathBuf),
}

/// A bind mount into the chroot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindMount {
    /// Host path mounted.
    pub source: PathBuf,
    /// Destination inside the chroot.
    pub target: PathBuf,
    /// Mount read-only.
    pub read_only: bool,
}

/// Specification for a clean-chroot build.
#[derive(Debug, Clone)]
pub struct ChrootSpec {
    /// Absolute path to the chroot root (must exist, be a dir).
    pub chroot: PathBuf,
    /// Directory containing the PKGBUILD (bind-mounted into chroot).
    pub build_dir: PathBuf,
    /// Host directories to bind-mount (e.g. ccache, package cache).
    pub extra_mounts: Vec<BindMount>,
    /// Packages to pre-install inside the chroot (makedepends etc.).
    pub packages: Vec<String>,
    /// makepkg options (e.g. "--syncdeps", "--noconfirm").
    pub makepkg_args: Vec<String>,
    /// Reproducible-build timestamp (seconds since epoch).
    pub source_date_epoch: Option<u64>,
}

impl ChrootSpec {
    /// Create a spec with secure defaults: chroot + build dir only.
    pub fn new(chroot: impl Into<PathBuf>, build_dir: impl Into<PathBuf>) -> Self {
        Self {
            chroot: chroot.into(),
            build_dir: build_dir.into(),
            extra_mounts: Vec::new(),
            packages: Vec::new(),
            makepkg_args: vec!["--noconfirm".into(), "--needed".into()],
            source_date_epoch: None,
        }
    }
}

/// Validate a package name: lowercase alnum + `@._+-`, no spaces.
fn valid_pkg_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "@._+-".contains(c))
}

/// Validate the spec against the filesystem.
pub fn validate(spec: &ChrootSpec) -> Result<(), ChrootError> {
    if !spec.chroot.is_absolute() {
        return Err(ChrootError::RelativeChroot(spec.chroot.clone()));
    }
    if !spec.chroot.is_dir() {
        return Err(if spec.chroot.exists() {
            ChrootError::NotDir(spec.chroot.clone())
        } else {
            ChrootError::MissingChroot(spec.chroot.clone())
        });
    }
    if !spec.build_dir.join("PKGBUILD").is_file() {
        return Err(ChrootError::MissingPkgbuild(spec.build_dir.clone()));
    }
    for m in &spec.extra_mounts {
        if !m.source.exists() {
            return Err(ChrootError::MissingMountSource(m.source.clone()));
        }
        if !m.target.is_absolute() {
            return Err(ChrootError::BadPkgName(format!(
                "mount target '{}' must be absolute",
                m.target.display()
            )));
        }
    }
    for p in &spec.packages {
        if !valid_pkg_name(p) {
            return Err(ChrootError::BadPkgName(p.clone()));
        }
    }
    Ok(())
}

/// Ordered bind-mount plan: chroot pseudo-fs first, then build dir,
/// then extras. Cleanup runs in exact reverse.
pub fn mount_plan(spec: &ChrootSpec) -> Vec<BindMount> {
    let mut plan = vec![
        // Minimal runtime mounts a chroot needs.
        BindMount {
            source: PathBuf::from("/proc"),
            target: spec.chroot.join("proc"),
            read_only: false,
        },
        BindMount {
            source: PathBuf::from("/sys"),
            target: spec.chroot.join("sys"),
            read_only: true,
        },
        BindMount {
            source: PathBuf::from("/dev"),
            target: spec.chroot.join("dev"),
            read_only: false,
        },
        // The build directory itself.
        BindMount {
            source: spec.build_dir.clone(),
            target: spec.chroot.join("build"),
            read_only: false,
        },
    ];
    plan.extend(spec.extra_mounts.iter().cloned());
    plan
}

/// Unmount commands in reverse order of `mount_plan`.
pub fn unmount_plan(spec: &ChrootSpec) -> Vec<PathBuf> {
    mount_plan(spec)
        .iter()
        .rev()
        .map(|m| m.target.clone())
        .collect()
}

/// Environment variables for the in-chroot makepkg invocation.
pub fn build_env(spec: &ChrootSpec) -> Vec<(String, String)> {
    let mut env = vec![
        ("TERM".into(), "xterm".into()),
        ("MAKEFLAGS".into(), "-j$(nproc)".into()),
    ];
    if let Some(epoch) = spec.source_date_epoch {
        env.push(("SOURCE_DATE_EPOCH".into(), epoch.to_string()));
    }
    env
}

/// The command sequence to run inside the chroot.
/// Returns (description, argv) pairs for logging/plan inspection.
pub fn command_plan(spec: &ChrootSpec) -> Vec<(String, Vec<String>)> {
    let mut cmds = Vec::new();
    if !spec.packages.is_empty() {
        let mut argv = vec![
            "pacman".into(),
            "-Sy".into(),
            "--noconfirm".into(),
            "--needed".into(),
        ];
        argv.extend(spec.packages.iter().cloned());
        cmds.push(("install build deps".into(), argv));
    }
    let mut argv = vec!["makepkg".into()];
    argv.extend(spec.makepkg_args.iter().cloned());
    cmds.push(("build package".into(), argv));
    cmds
}

/// Full plan summary for `--dry-run` output.
pub fn plan_summary(spec: &ChrootSpec) -> String {
    let mounts = mount_plan(spec);
    let cmds = command_plan(spec);
    let mut s = format!(
        "chroot: {}\nbuild dir: {}\n",
        spec.chroot.display(),
        spec.build_dir.display()
    );
    s.push_str(&format!("bind mounts: {}\n", mounts.len()));
    for m in &mounts {
        s.push_str(&format!(
            "  {} -> {}{}\n",
            m.source.display(),
            m.target.display(),
            if m.read_only { " (ro)" } else { "" }
        ));
    }
    for (desc, argv) in &cmds {
        s.push_str(&format!("cmd [{}]: {}\n", desc, argv.join(" ")));
    }
    if let Some(e) = spec.source_date_epoch {
        s.push_str(&format!("SOURCE_DATE_EPOCH={e}\n"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn tmp_chroot() -> PathBuf {
        let d = std::env::temp_dir().join(format!("chroot-test-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn tmp_build() -> PathBuf {
        let d = std::env::temp_dir().join(format!("chroot-build-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("PKGBUILD"), "pkgname=x\npkgver=1\n").unwrap();
        d
    }

    #[test]
    fn validate_accepts_good_spec() {
        // Arrange
        let spec = ChrootSpec::new(tmp_chroot(), tmp_build());
        // Act & Assert
        assert!(validate(&spec).is_ok());
    }

    #[test]
    fn validate_rejects_relative_chroot() {
        // Arrange
        let spec = ChrootSpec::new("relative/path", tmp_build());
        // Act & Assert
        assert!(matches!(
            validate(&spec),
            Err(ChrootError::RelativeChroot(_))
        ));
    }

    #[test]
    fn validate_rejects_missing_pkgbuild() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("no-pkgbuild-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let spec = ChrootSpec::new(tmp_chroot(), &dir);
        // Act & Assert
        assert!(matches!(
            validate(&spec),
            Err(ChrootError::MissingPkgbuild(_))
        ));
    }

    #[test]
    fn validate_rejects_bad_package_names() {
        // Arrange
        let mut spec = ChrootSpec::new(tmp_chroot(), tmp_build());
        spec.packages = vec!["Bad Name".into()];
        // Act & Assert
        assert!(matches!(validate(&spec), Err(ChrootError::BadPkgName(_))));
    }

    #[test]
    fn mount_plan_includes_runtime_and_build() {
        // Arrange
        let spec = ChrootSpec::new(tmp_chroot(), tmp_build());
        // Act
        let plan = mount_plan(&spec);
        // Assert
        assert!(plan.iter().any(|m| m.source == Path::new("/proc")));
        assert!(plan.iter().any(|m| m.target.ends_with("build")));
        assert!(plan
            .iter()
            .any(|m| m.source == Path::new("/sys") && m.read_only));
    }

    #[test]
    fn unmount_plan_is_reverse() {
        // Arrange
        let spec = ChrootSpec::new(tmp_chroot(), tmp_build());
        // Act
        let mounts = mount_plan(&spec);
        let unmounts = unmount_plan(&spec);
        // Assert
        assert_eq!(mounts.len(), unmounts.len());
        assert_eq!(mounts.first().unwrap().target, *unmounts.last().unwrap());
    }

    #[test]
    fn command_plan_includes_deps_and_makepkg() {
        // Arrange
        let mut spec = ChrootSpec::new(tmp_chroot(), tmp_build());
        spec.packages = vec!["cmake".into(), "ninja".into()];
        // Act
        let cmds = command_plan(&spec);
        // Assert
        assert_eq!(cmds.len(), 2);
        assert!(cmds[0].1.windows(2).any(|w| w == ["-Sy", "--noconfirm"]));
        assert!(cmds[1].1.contains(&"makepkg".to_string()));
    }

    #[test]
    fn env_includes_source_date_epoch() {
        // Arrange
        let mut spec = ChrootSpec::new(tmp_chroot(), tmp_build());
        spec.source_date_epoch = Some(1700000000);
        // Act
        let env = build_env(&spec);
        // Assert
        assert!(env
            .iter()
            .any(|(k, v)| k == "SOURCE_DATE_EPOCH" && v == "1700000000"));
    }

    #[test]
    fn plan_summary_is_deterministic() {
        // Arrange
        let spec = ChrootSpec::new(tmp_chroot(), tmp_build());
        // Act
        let a = plan_summary(&spec);
        let b = plan_summary(&spec);
        // Assert
        assert_eq!(a, b);
        assert!(a.contains("bind mounts:"));
    }
}
