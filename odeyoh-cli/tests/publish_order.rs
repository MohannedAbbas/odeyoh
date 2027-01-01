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

fn publish_order() -> Vec<String> {
    let script = fs::read_to_string(workspace_root().join("scripts/publish-crates.sh"))
        .expect("read scripts/publish-crates.sh");
    let start = script.find("CRATES=(").expect("CRATES=( in publish script") + "CRATES=(".len();
    let rest = &script[start..];
    let end = rest
        .find(")\n")
        .expect("closing ) for CRATES in publish script");
    rest[..end]
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.trim_matches('"').to_owned())
        .collect()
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
