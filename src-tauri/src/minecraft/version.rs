use crate::error::{AppError, AppResult};
use crate::util::read_json;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VersionJson {
    #[serde(default)]
    pub id: String,
    #[serde(default, rename = "type")]
    pub version_type: String,
    #[serde(default)]
    pub main_class: String,
    #[serde(default)]
    pub inherits_from: Option<String>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    #[serde(default, rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    #[serde(default)]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub assets: Option<String>,
    #[serde(default)]
    pub downloads: Option<VersionDownloads>,
    #[serde(default)]
    pub java_version: Option<JavaVersion>,
    #[serde(default)]
    pub logging: Option<Logging>,
    #[serde(default)]
    pub jar: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VersionDownloads {
    #[serde(default)]
    pub client: Option<Artifact>,
    #[serde(default)]
    pub server: Option<Artifact>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    #[serde(default)]
    pub component: String,
    #[serde(default)]
    pub major_version: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndexRef {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub total_size: u64,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub url: String,
}

impl Artifact {
    /// Nombre de archivo seguro para artefactos que solo traen URL.
    pub fn file_name(&self) -> String {
        if !self.id.is_empty() {
            return self.id.clone();
        }
        if let Some(name) = self.path.rsplit('/').next().filter(|n| !n.is_empty()) {
            return name.to_string();
        }
        if let Some(name) = self.url.rsplit('/').next().filter(|n| !n.is_empty()) {
            return name.to_string();
        }
        "artifact.bin".into()
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub downloads: LibraryDownloads,
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub rules: Option<Vec<Rule>>,
    #[serde(default)]
    pub extract: Option<Extract>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDownloads {
    #[serde(default)]
    pub artifact: Option<Artifact>,
    #[serde(default)]
    pub classifiers: HashMap<String, Artifact>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OsRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Argument>,
    #[serde(default)]
    pub jvm: Vec<Argument>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Conditional {
        rules: Vec<Rule>,
        value: ArgumentValue,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ArgumentValue {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Logging {
    #[serde(default)]
    pub client: Option<LoggingClient>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LoggingClient {
    #[serde(default)]
    pub argument: String,
    #[serde(default)]
    pub file: Artifact,
    #[serde(default, rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone)]
pub struct ResolvedVersion {
    pub id: String,
    pub base_id: String,
    pub client_jar_id: String,
    pub version_type: String,
    pub main_class: String,
    pub libraries: Vec<Library>,
    pub arguments: Option<Arguments>,
    pub minecraft_arguments: Option<String>,
    pub asset_index: Option<AssetIndexRef>,
    pub assets: Option<String>,
    pub downloads: Option<VersionDownloads>,
    pub java_major: u32,
    pub logging: Option<LoggingClient>,
}

pub fn version_json_path(shared: &Path, id: &str) -> PathBuf {
    shared.join("versions").join(id).join(format!("{id}.json"))
}

pub fn version_jar_path(shared: &Path, id: &str) -> PathBuf {
    shared.join("versions").join(id).join(format!("{id}.jar"))
}

pub fn read_version_json(shared: &Path, id: &str) -> AppResult<VersionJson> {
    let path = version_json_path(shared, id);
    if !path.exists() {
        return Err(AppError::NotFound(format!(
            "No está instalada la versión {id}. Pulsa Instalar o Reinstalar."
        )));
    }
    read_json(&path)
}

pub fn resolve_version(shared: &Path, id: &str) -> AppResult<ResolvedVersion> {
    resolve_inner(shared, id, 0)
}

fn resolve_inner(shared: &Path, id: &str, depth: u32) -> AppResult<ResolvedVersion> {
    if depth > 8 {
        return Err(AppError::Validation(
            "La cadena de herencia de versiones es demasiado profunda.".into(),
        ));
    }
    let mut json = read_version_json(shared, id)?;
    if json.id.is_empty() {
        json.id = id.to_string();
    }
    if let Some(parent_id) = json.inherits_from.clone() {
        let parent = resolve_inner(shared, &parent_id, depth + 1)?;
        let mut libraries = json.libraries.clone();
        libraries.extend(parent.libraries.clone());
        let arguments = merge_arguments(parent.arguments.clone(), json.arguments.clone());
        let java_major = match json.java_version.as_ref().map(|j| j.major_version).unwrap_or(0) {
            0 => parent.java_major,
            child => child.max(parent.java_major),
        };
        let mut logging = json.logging.and_then(|l| l.client);
        if logging.is_none() {
            logging = parent.logging.clone();
        }
        let downloads = if json
            .downloads
            .as_ref()
            .and_then(|d| d.client.as_ref())
            .is_some()
        {
            json.downloads.clone()
        } else {
            parent.downloads.clone()
        };
        let asset_index = json.asset_index.clone().or(parent.asset_index.clone());
        let assets = json.assets.clone().or(parent.assets.clone());
        let client_jar_id = json
            .jar
            .clone()
            .filter(|j| !j.is_empty())
            .unwrap_or_else(|| parent.client_jar_id.clone());
        return Ok(ResolvedVersion {
            id: json.id,
            base_id: parent.base_id,
            client_jar_id,
            version_type: if json.version_type.is_empty() {
                parent.version_type
            } else {
                json.version_type
            },
            main_class: if json.main_class.is_empty() {
                parent.main_class
            } else {
                json.main_class
            },
            libraries,
            arguments,
            minecraft_arguments: json
                .minecraft_arguments
                .clone()
                .or(parent.minecraft_arguments.clone()),
            asset_index,
            assets,
            downloads,
            java_major,
            logging,
        });
    }

    let base_id = json.id.clone();
    let client_jar_id = json
        .jar
        .clone()
        .filter(|j| !j.is_empty())
        .unwrap_or_else(|| base_id.clone());
    let java_major = json
        .java_version
        .as_ref()
        .map(|j| j.major_version)
        .filter(|m| *m > 0)
        .unwrap_or_else(|| fallback_java_major(&base_id));
    Ok(ResolvedVersion {
        id: json.id,
        base_id,
        client_jar_id,
        version_type: if json.version_type.is_empty() {
            "release".into()
        } else {
            json.version_type
        },
        main_class: json.main_class,
        libraries: json.libraries,
        arguments: json.arguments,
        minecraft_arguments: json.minecraft_arguments,
        asset_index: json.asset_index,
        assets: json.assets,
        downloads: json.downloads,
        java_major,
        logging: json.logging.and_then(|l| l.client),
    })
}

fn merge_arguments(
    parent: Option<Arguments>,
    child: Option<Arguments>,
) -> Option<Arguments> {
    match (parent, child) {
        (None, None) => None,
        (Some(parent), None) => Some(parent),
        (None, Some(child)) => Some(child),
        (Some(mut parent), Some(child)) => {
            parent.game.extend(child.game);
            parent.jvm.extend(child.jvm);
            Some(parent)
        }
    }
}

fn fallback_java_major(mc: &str) -> u32 {
    // Tabla de compatibilidad para versiones que no declaran javaVersion.
    let Some(version) = parse_mc_version(mc) else {
        return 21;
    };
    if version >= (1, 20, 5) {
        21
    } else if version >= (1, 18, 0) {
        17
    } else if version >= (1, 17, 0) {
        16
    } else {
        8
    }
}

fn parse_mc_version(value: &str) -> Option<(u32, u32, u32)> {
    let mut parts = value.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts
        .next()
        .and_then(|p| p.split('-').next())
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    Some((major, minor, patch))
}

pub fn os_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

pub fn os_arch_bits() -> &'static str {
    if cfg!(target_arch = "x86_64") || cfg!(target_arch = "aarch64") {
        "64"
    } else {
        "32"
    }
}

pub fn rules_allow(rules: &[Rule], features: &HashMap<String, bool>) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        let mut matches = true;
        if let Some(os) = &rule.os {
            if let Some(name) = &os.name {
                if !name.eq_ignore_ascii_case(os_name()) {
                    matches = false;
                }
            }
            if let Some(arch) = &os.arch {
                let arch = arch.to_ascii_lowercase();
                let current = if cfg!(target_arch = "x86_64") {
                    "x86_64"
                } else if cfg!(target_arch = "aarch64") {
                    "arm64"
                } else {
                    "x86"
                };
                let ok = match arch.as_str() {
                    "x86" => current == "x86",
                    "x86_64" | "amd64" => current == "x86_64",
                    "arm64" | "aarch64" => current == "arm64",
                    _ => true,
                };
                if !ok {
                    matches = false;
                }
            }
            if let Some(version_regex) = &os.version {
                if let Ok(regex) = regex::Regex::new(version_regex) {
                    let os_version = if cfg!(windows) { "10.0" } else { "" };
                    if !regex.is_match(os_version) {
                        matches = false;
                    }
                }
            }
        }
        if let Some(rule_features) = &rule.features {
            for (name, value) in rule_features {
                if features.get(name).copied().unwrap_or(false) != *value {
                    matches = false;
                    break;
                }
            }
        }
        if matches {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

pub fn library_allowed(library: &Library, features: &HashMap<String, bool>) -> bool {
    match &library.rules {
        Some(rules) => rules_allow(rules, features),
        None => true,
    }
}

pub fn native_classifier(library: &Library) -> Option<String> {
    let natives = library.natives.as_ref()?;
    let os = os_name();
    let bits = os_arch_bits();
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if bits == "64" {
        "64"
    } else {
        "32"
    };
    let direct = natives
        .get(os)
        .or_else(|| natives.get(&format!("natives-{os}")));
    if let Some(value) = direct {
        return Some(value.replace("${arch}", arch));
    }
    for key in [
        format!("natives-{os}-{arch}"),
        format!("natives-{os}"),
        format!("{os}-{arch}"),
    ] {
        if let Some(value) = natives.get(&key) {
            return Some(value.replace("${arch}", arch));
        }
    }
    None
}

pub fn collect_arguments(
    arguments: &[Argument],
    features: &HashMap<String, bool>,
) -> Vec<String> {
    let mut result = Vec::new();
    for argument in arguments {
        match argument {
            Argument::Plain(value) => result.push(value.clone()),
            Argument::Conditional { rules, value } => {
                if rules_allow(rules, features) {
                    match value {
                        ArgumentValue::One(value) => result.push(value.clone()),
                        ArgumentValue::Many(values) => result.extend(values.clone()),
                    }
                }
            }
        }
    }
    result
}

pub fn artifact_path(libraries_root: &Path, artifact: &Artifact) -> AppResult<PathBuf> {
    let rel = crate::util::safe_relative_path(&artifact.path)?;
    Ok(libraries_root.join(rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_rules() {
        let rules = vec![Rule {
            action: "allow".into(),
            os: Some(OsRule {
                name: Some("windows".into()),
                ..Default::default()
            }),
            ..Default::default()
        }];
        let features = HashMap::new();
        if cfg!(windows) {
            assert!(rules_allow(&rules, &features));
        } else {
            assert!(!rules_allow(&rules, &features));
        }
    }
}
