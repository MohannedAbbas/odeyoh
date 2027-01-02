use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use toml::Value;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("odeyoh-cli lives under the workspace root")
        .to_path_buf()
}

fn read_toml(path: PathBuf) -> Value {
    let source = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    toml::from_str(&source)
        .unwrap_or_else(|error| panic!("failed to parse {}: {error}", path.display()))
}

fn crate_list_from_script(relative_path: &str) -> Vec<String> {
    let script = fs::read_to_string(workspace_root().join(relative_path))
        .unwrap_or_else(|error| panic!("failed to read {relative_path}: {error}"));
    let start = script
        .find("CRATES=(")
        .unwrap_or_else(|| panic!("CRATES=( in {relative_path}"))
        + "CRATES=(".len();
    let rest = &script[start..];
    let end = rest
        .find(")\n")
        .unwrap_or_else(|| panic!("closing ) for CRATES in {relative_path}"));
    rest[..end]
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.trim_matches('"').to_owned())
        .collect()
}

fn publish_order() -> Vec<String> {
    crate_list_from_script("scripts/publish-crates.sh")
}

#[test]
fn publish_order_covers_every_workspace_member_exactly_once() {
    let root = read_toml(workspace_root().join("Cargo.toml"));
    let members: BTreeSet<String> = root["workspace"]["members"]
        .as_array()
        .expect("workspace.members")
        .iter()
        .map(|member| member.as_str().expect("member string").to_owned())
        .collect();

    let order = publish_order();
    let ordered: BTreeSet<String> = order.iter().cloned().collect();

    assert_eq!(
        order.len(),
        ordered.len(),
        "duplicate crate in publish order: {order:?}"
    );
    assert_eq!(
        ordered, members,
        "publish order must cover every workspace member"
    );
}

#[test]
fn workspace_dependency_versions_match_the_workspace_version() {
    let root = read_toml(workspace_root().join("Cargo.toml"));
    let version = root["workspace"]["package"]["version"]
        .as_str()
        .expect("workspace.package.version");
    let dependencies = root["workspace"]["dependencies"]
        .as_table()
        .expect("workspace.dependencies");
    let mut mismatches = Vec::new();

    for member in root["workspace"]["members"]
        .as_array()
        .expect("workspace.members")
    {
        let member = member.as_str().expect("member string");
        // Leaf packages such as the CLI binary are workspace members but are
        // not listed in `[workspace.dependencies]`.
        let Some(spec) = dependencies.get(member) else {
            continue;
        };
        let pinned = spec
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("missing version for workspace dependency {member}"));
        if pinned != version {
            mismatches.push(format!(
                "{member} is pinned to {pinned}, workspace version is {version}"
            ));
        }
    }

    assert!(
        mismatches.is_empty(),
        "workspace dependency versions must match workspace.package.version:\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn every_workspace_dependency_is_published_before_its_dependent() {
    let root = workspace_root();
    let order = publish_order();
    let mut failures = Vec::new();

    for (index, crate_name) in order.iter().enumerate() {
        let manifest = read_toml(root.join(crate_name).join("Cargo.toml"));
        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            let Some(table) = manifest.get(section).and_then(Value::as_table) else {
                continue;
            };
            for dependency in table.keys() {
                let Some(dependency_index) = order.iter().position(|name| name == dependency)
                else {
                    continue;
                };
                if dependency_index >= index {
                    failures.push(format!(
                        "{crate_name} [{section}] depends on {dependency}, but {dependency} is at position {dependency_index} and {crate_name} is at position {index}"
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "publish order violates workspace dependencies:\n{}",
        failures.join("\n")
    );
}

#[test]
fn publish_dry_run_script_covers_the_publish_order() {
    assert_eq!(
        crate_list_from_script("scripts/publish-dry-run.sh"),
        publish_order(),
        "scripts/publish-dry-run.sh must follow scripts/publish-crates.sh order"
    );
}

#[test]
fn every_workspace_crate_has_docs_and_package_metadata() {
    const ALLOWED_CATEGORIES: &[&str] = &[
        "accessibility",
        "artificial-intelligence",
        "command-line-utilities",
        "development-tools",
        "filesystem",
        "gui",
        "multimedia::audio",
        "os::linux-apis",
        "text-processing",
    ];

    let root = workspace_root();
    let workspace = read_toml(root.join("Cargo.toml"));
    let mut failures = Vec::new();
    for member in workspace["workspace"]["members"]
        .as_array()
        .expect("workspace.members")
    {
        let member = member.as_str().expect("member string");
        let manifest = read_toml(root.join(member).join("Cargo.toml"));
        let package = manifest["package"].as_table().expect("package table");

        if package.get("readme").and_then(Value::as_str) != Some("README.md") {
            failures.push(format!("{member}: readme must be explicitly `README.md`"));
        }
        if !root.join(member).join("README.md").is_file() {
            failures.push(format!("{member}: README.md is missing"));
        }
        let repository_ok = match package.get("repository") {
            Some(Value::String(value)) => value == "https://github.com/MohannedAbbas/odeyoh",
            Some(Value::Table(table)) => {
                table.get("workspace").and_then(Value::as_bool) == Some(true)
            }
            _ => false,
        };
        if !repository_ok {
            failures.push(format!(
                "{member}: repository must be set or inherit workspace.package.repository"
            ));
        }

        let keywords = package
            .get("keywords")
            .and_then(Value::as_array)
            .map(|values| values.iter().filter_map(Value::as_str).collect::<Vec<_>>())
            .unwrap_or_default();
        if keywords.is_empty() || keywords.len() > 5 {
            failures.push(format!("{member}: expected 1..=5 keywords"));
        }
        for keyword in &keywords {
            let valid = !keyword.is_empty()
                && keyword.len() <= 20
                && keyword
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if !valid {
                failures.push(format!("{member}: invalid keyword `{keyword}`"));
            }
        }

        let categories = package
            .get("categories")
            .and_then(Value::as_array)
            .map(|values| values.iter().filter_map(Value::as_str).collect::<Vec<_>>())
            .unwrap_or_default();
        if categories.is_empty() || categories.len() > 5 {
            failures.push(format!("{member}: expected 1..=5 categories"));
        }
        for category in &categories {
            if !ALLOWED_CATEGORIES.contains(category) {
                failures.push(format!("{member}: unknown category `{category}`"));
            }
        }

        let docs_rs = manifest
            .get("package")
            .and_then(|package| package.get("metadata"))
            .and_then(|metadata| metadata.get("docs"))
            .and_then(|docs| docs.get("rs"));
        if docs_rs
            .and_then(|rs| rs.get("all-features"))
            .and_then(Value::as_bool)
            != Some(true)
        {
            failures.push(format!(
                "{member}: package.metadata.docs.rs.all-features must be true"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "crate package/docs metadata is incomplete:\n{}",
        failures.join("\n")
    );
}
