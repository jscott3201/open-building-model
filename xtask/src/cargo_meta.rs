//! The packages of a workspace and their crate roots, as cargo itself
//! reports them (`cargo metadata --no-deps`), so a check never guesses where
//! a crate root is: `[lib] path`, `[[bin]] path`, `src/bin/<name>/main.rs`
//! and build scripts are all in cargo's answer.

use std::path::{Component, Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// One package of the workspace.
#[derive(Debug)]
pub struct Package {
    /// The package name.
    pub name: String,
    /// Its manifest, relative to the workspace root with `/` separators, or
    /// `None` when the manifest is outside the root.
    pub manifest: Option<String>,
    /// Its targets.
    pub targets: Vec<Target>,
}

/// One target of a package: a crate.
#[derive(Debug)]
pub struct Target {
    /// The target name.
    pub name: String,
    /// Cargo's kinds for it: `lib`, `bin`, `proc-macro`, `custom-build`,
    /// `test`, `example`, `bench` and the other library kinds.
    pub kinds: Vec<String>,
    /// The crate root, relative to the workspace root, or `None` when it is
    /// outside the root.
    pub root: Option<String>,
}

impl Target {
    /// Whether this is a library, binary, proc-macro or build script: the
    /// crates that ship or run at build time. Tests, examples and benches
    /// are not.
    pub fn ships(&self) -> bool {
        self.kinds
            .iter()
            .any(|kind| !matches!(kind.as_str(), "test" | "example" | "bench"))
    }
}

/// Asks cargo for the packages of the workspace at `root`. An error is a
/// failure of the check that asked: what cargo cannot read, the gate cannot
/// cover.
pub fn packages(root: &Path) -> Result<Vec<Package>, String> {
    // Under `cargo xtask`, CARGO is the cargo that started this tool.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    // As for the cargo commands of the gate: no variable may change what
    // cargo reports, such as the lockfile it reads.
    crate::env::set(
        &mut command,
        &crate::env::parent(),
        crate::env::strips_for_tools,
    );
    let output = command
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(root.join("Cargo.toml"))
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run cargo metadata: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "cargo metadata failed: {}",
            crate::text::shown(stderr.trim())
        ));
    }
    let root = root
        .canonicalize()
        .map_err(|e| format!("cannot resolve the workspace root: {e}"))?;
    let json: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("cargo metadata printed JSON that cannot be read: {e}"))?;
    let listed = json["packages"]
        .as_array()
        .ok_or("cargo metadata listed no packages")?;
    listed
        .iter()
        .map(|package| read_package(package, &root))
        .collect()
}

fn read_package(package: &Value, root: &Path) -> Result<Package, String> {
    let text = |value: &Value, what: &str| -> Result<String, String> {
        value
            .as_str()
            .map(str::to_owned)
            .ok_or(format!("cargo metadata: no {what}"))
    };
    let name = text(&package["name"], "package name")?;
    let manifest = relative(&text(&package["manifest_path"], "manifest path")?, root);
    let mut targets = Vec::new();
    for target in package["targets"]
        .as_array()
        .ok_or("cargo metadata: no targets")?
    {
        let kinds = target["kind"]
            .as_array()
            .ok_or("cargo metadata: no target kind")?
            .iter()
            .map(|kind| text(kind, "target kind"))
            .collect::<Result<Vec<_>, _>>()?;
        targets.push(Target {
            name: text(&target["name"], "target name")?,
            kinds,
            root: relative(&text(&target["src_path"], "target source path")?, root),
        });
    }
    Ok(Package {
        name,
        manifest,
        targets,
    })
}

/// `path` relative to `root` with `/` separators, if it is inside it. A
/// path that cannot be resolved and still steps up a folder (`..`) is not
/// known to be inside.
fn relative(path: &str, root: &Path) -> Option<String> {
    let path = PathBuf::from(path);
    let path = path.canonicalize().unwrap_or(path);
    let inside = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for part in inside.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fixture::Fixture;

    #[test]
    fn cargo_reports_default_and_custom_crate_roots() {
        let fixture = Fixture::workspace()
            .package("crates/a", "")
            .file("crates/a/src/lib.rs", "")
            .file("crates/a/src/bin/tool/main.rs", "fn main() {}\n")
            .file("crates/a/build.rs", "fn main() {}\n")
            .file("crates/a/tests/it.rs", "")
            .package("crates/b", "[lib]\npath = \"lib/entry.rs\"\n")
            .file("crates/b/lib/entry.rs", "");
        let packages = packages(fixture.root()).unwrap();
        let mut found: Vec<String> = packages
            .iter()
            .flat_map(|package| &package.targets)
            .map(|t| {
                format!(
                    "{} {} {}",
                    t.kinds.join("+"),
                    t.root.as_deref().unwrap(),
                    t.ships()
                )
            })
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                "bin crates/a/src/bin/tool/main.rs true",
                "custom-build crates/a/build.rs true",
                "lib crates/a/src/lib.rs true",
                "lib crates/b/lib/entry.rs true",
                "test crates/a/tests/it.rs false",
            ]
        );
        let manifests: Vec<_> = packages
            .iter()
            .map(|p| p.manifest.as_deref().unwrap())
            .collect();
        assert_eq!(manifests, ["crates/a/Cargo.toml", "crates/b/Cargo.toml"]);
        assert_eq!(packages[0].name, "a");
    }

    #[test]
    fn only_a_path_known_to_be_inside_the_root_is_relative() {
        let fixture = Fixture::new().file("crates/a/src/lib.rs", "");
        let root = fixture.root().canonicalize().unwrap();
        let at = |path: &str| relative(&root.join(path).to_string_lossy(), &root);
        assert_eq!(
            at("crates/a/src/lib.rs").as_deref(),
            Some("crates/a/src/lib.rs")
        );
        assert_eq!(
            at("crates/a/../a/src/lib.rs").as_deref(),
            Some("crates/a/src/lib.rs")
        );
        // Not there, so not resolved: a `..` could lead anywhere.
        assert_eq!(at("crates/a/../../../far.rs"), None);
        assert_eq!(
            at("crates/a/src/gone.rs").as_deref(),
            Some("crates/a/src/gone.rs")
        );
        assert_eq!(relative("/somewhere/else/lib.rs", &root), None);
    }

    #[test]
    fn a_tree_cargo_cannot_read_is_an_error() {
        let fixture = Fixture::new().file("Cargo.toml", "[workspace\n");
        let error = packages(fixture.root()).unwrap_err();
        assert!(error.starts_with("cargo metadata failed:"), "{error}");
        let fixture = Fixture::new().file("README.md", "no manifest\n");
        assert!(packages(fixture.root()).is_err());
    }
}
