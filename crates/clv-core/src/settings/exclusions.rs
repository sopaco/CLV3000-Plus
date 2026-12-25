//! Scoped user exclusions.
//!
//! An exclusion used to be a bare path that pruned the whole scan. That is
//! right for "never touch this tree", but wrong for "don't offer this as
//! cleanup, I still want to see its large files". A path now carries the set of
//! scopes it protects: Cleanup, Large files and the space-analysis walk.
//!
//! Legacy files store plain strings; those parse as "all scopes", which is
//! exactly what they meant before scopes existed.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::path::{Path, PathBuf};

/// Which consumer an exclusion protects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExcludeScope {
    /// Cleanup rules and the executor's pre-delete recheck.
    Cleanup,
    /// The large-files list.
    LargeFiles,
    /// The space-analysis walk.
    Analysis,
}

impl ExcludeScope {
    /// Declaration order is the display order and the sort order.
    pub const ALL: [ExcludeScope; 3] = [
        ExcludeScope::Cleanup,
        ExcludeScope::LargeFiles,
        ExcludeScope::Analysis,
    ];
}

/// One excluded path and the scopes it applies to.
///
/// Serialized as `{ "path": "...", "scopes": ["cleanup", ...] }`. Deserializes
/// a bare string as all scopes so pre-scope settings files keep working.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcludePath {
    pub path: PathBuf,
    pub scopes: Vec<ExcludeScope>,
}

impl ExcludePath {
    pub fn all(path: PathBuf) -> Self {
        Self {
            path,
            scopes: ExcludeScope::ALL.to_vec(),
        }
    }

    pub fn covers(&self, scope: ExcludeScope) -> bool {
        self.scopes.contains(&scope)
    }

    /// True when every consumer is protected, i.e. the path is excluded in the
    /// old, unscoped sense.
    pub fn covers_all(&self) -> bool {
        ExcludeScope::ALL.iter().all(|scope| self.covers(*scope))
    }

    /// Flip one scope on or off. Callers normalize afterwards, and a path with
    /// no scopes left is dropped there — an exclusion that protects nothing is
    /// not a row.
    pub fn toggle(&mut self, scope: ExcludeScope) {
        if let Some(index) = self.scopes.iter().position(|candidate| *candidate == scope) {
            self.scopes.remove(index);
        } else {
            self.scopes.push(scope);
            self.scopes.sort();
        }
    }
}

impl Serialize for ExcludePath {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        #[derive(Serialize)]
        struct Repr<'a> {
            path: &'a Path,
            scopes: &'a [ExcludeScope],
        }
        Repr {
            path: &self.path,
            scopes: &self.scopes,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ExcludePath {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            /// Pre-scope settings files.
            Plain(PathBuf),
            Scoped {
                path: PathBuf,
                /// Missing means "written before scopes existed on an object",
                /// so it means all scopes; an explicit empty list protects
                /// nothing and is dropped by [`normalize_excludes`].
                #[serde(default)]
                scopes: Option<Vec<ExcludeScope>>,
            },
        }

        match Repr::deserialize(deserializer)? {
            Repr::Plain(path) => Ok(Self::all(path)),
            Repr::Scoped { path, scopes } => Ok(Self {
                path,
                scopes: scopes.unwrap_or_else(|| ExcludeScope::ALL.to_vec()),
            }),
        }
    }
}

/// Deduplicate by path (component-wise, so Windows case differences collapse),
/// union the scopes of repeated paths, drop empty paths and entries nothing
/// protects, and order scopes the way the UI shows them.
pub fn normalize_excludes(entries: Vec<ExcludePath>) -> Vec<ExcludePath> {
    let mut out: Vec<ExcludePath> = Vec::new();
    for entry in entries {
        if entry.path.as_os_str().is_empty() {
            continue;
        }
        let mut scopes: Vec<ExcludeScope> = ExcludeScope::ALL
            .iter()
            .copied()
            .filter(|scope| entry.covers(*scope))
            .collect();
        if scopes.is_empty() {
            continue;
        }
        match out
            .iter_mut()
            .find(|existing| same_path(&existing.path, &entry.path))
        {
            Some(existing) => {
                for scope in scopes {
                    if !existing.covers(scope) {
                        existing.scopes.push(scope);
                    }
                }
                existing.scopes.sort();
            }
            None => {
                scopes.shrink_to_fit();
                out.push(ExcludePath {
                    path: entry.path,
                    scopes,
                });
            }
        }
    }
    out
}

fn same_path(a: &Path, b: &Path) -> bool {
    crate::paths::is_under(a, b) && crate::paths::is_under(b, a)
}

/// True when `path` is excluded for `scope`.
///
/// Component-wise prefix match, shared with the scanner's walk pruning and the
/// executor's recheck so both read an exclusion the same way.
pub fn covered(path: &Path, excludes: &[ExcludePath], scope: ExcludeScope) -> bool {
    excludes
        .iter()
        .any(|exclude| exclude.covers(scope) && crate::paths::is_under(path, &exclude.path))
}

/// Owned copy of the paths protecting `scope`, for callers that walk on another
/// thread (`analyze` takes a plain path list).
pub fn paths_for_scope(excludes: &[ExcludePath], scope: ExcludeScope) -> Vec<PathBuf> {
    excludes
        .iter()
        .filter(|exclude| exclude.covers(scope))
        .map(|exclude| exclude.path.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scoped(path: &str, scopes: &[ExcludeScope]) -> ExcludePath {
        ExcludePath {
            path: PathBuf::from(path),
            scopes: scopes.to_vec(),
        }
    }

    #[test]
    fn a_legacy_string_covers_every_scope() {
        let parsed: ExcludePath = serde_json::from_str(r#""/home/me/cache""#).unwrap();
        assert_eq!(parsed.path, PathBuf::from("/home/me/cache"));
        assert!(parsed.covers_all());
    }

    #[test]
    fn scoped_entries_round_trip_as_objects() {
        let entry = scoped("/home/me/cache", &[ExcludeScope::Cleanup]);
        let json = serde_json::to_string(&entry).unwrap();
        assert_eq!(json, r#"{"path":"/home/me/cache","scopes":["cleanup"]}"#);
        let parsed: ExcludePath = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, entry);
    }

    #[test]
    fn an_object_without_scopes_keeps_the_old_meaning() {
        let parsed: ExcludePath = serde_json::from_str(r#"{"path":"/home/me/cache"}"#).unwrap();
        assert!(parsed.covers_all());
    }

    #[test]
    fn normalizing_unions_repeated_paths_and_drops_empty_ones() {
        let normalized = normalize_excludes(vec![
            scoped("/home/me", &[ExcludeScope::Cleanup]),
            scoped("/home/me", &[ExcludeScope::Analysis]),
            scoped("/home/me", &[ExcludeScope::Cleanup]),
            scoped("", &ExcludeScope::ALL),
            scoped("/home/other", &[]),
        ]);
        assert_eq!(
            normalized,
            vec![scoped(
                "/home/me",
                &[ExcludeScope::Cleanup, ExcludeScope::Analysis]
            )]
        );
    }

    #[test]
    fn a_scope_only_protects_its_own_consumer() {
        let excludes = vec![scoped("/home/me/cache", &[ExcludeScope::LargeFiles])];
        let cache = Path::new("/home/me/cache/sub/file.bin");
        assert!(covered(cache, &excludes, ExcludeScope::LargeFiles));
        assert!(!covered(cache, &excludes, ExcludeScope::Cleanup));
        assert!(!covered(cache, &excludes, ExcludeScope::Analysis));
        // Prefix matching is component-wise: a sibling with the same prefix is
        // not inside the exclusion.
        assert!(!covered(
            Path::new("/home/me/cache2/file.bin"),
            &excludes,
            ExcludeScope::LargeFiles
        ));
        assert_eq!(
            paths_for_scope(&excludes, ExcludeScope::LargeFiles),
            vec![PathBuf::from("/home/me/cache")]
        );
        assert!(paths_for_scope(&excludes, ExcludeScope::Cleanup).is_empty());
    }

    #[test]
    fn toggling_off_every_scope_leaves_nothing_to_store() {
        let mut entry = scoped("/home/me/cache", &ExcludeScope::ALL);
        entry.toggle(ExcludeScope::Cleanup);
        entry.toggle(ExcludeScope::LargeFiles);
        entry.toggle(ExcludeScope::Analysis);
        assert!(normalize_excludes(vec![entry]).is_empty());
    }
}
