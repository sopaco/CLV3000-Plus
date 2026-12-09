//! Shared policy for orphan-residue discovery.
//!
//! Two producers look for residue of uninstalled apps: the cleanup scanner
//! ([`crate::orphans`], [`crate::orphans_windows`]) and the apps view
//! (`crate::apps`, via `LIBRARY_SLOTS`). Both must offer exactly the same
//! paths, so the slot table, the name allowlist and the containment check all
//! live here and both call into them; a policy change cannot reach one view
//! without reaching the other.
//!
//! An orphan entry is an app's whole data directory, which can mix caches with
//! documents, databases and credentials. Deleting the directory cannot spare a
//! subtree, so mixed locations are narrowed to the children listed here. The
//! list is an allowlist on purpose: a name that is not recognised is never
//! offered for deletion, so an unknown layout fails closed.
//!
//! Every entry must answer one question: *could a user have written this?* A
//! name that is only a rebuildable cache by definition belongs here; anything
//! that can hold user content does not. `blob_storage`, `CachedData` and
//! `CacheStorage` are deliberately absent for that reason.

use crate::paths::is_under;
use std::path::{Path, PathBuf};

/// First-level directory names that hold only rebuildable cache or diagnostic
/// output. Matched case-insensitively and exactly, never as a prefix.
pub(crate) const DISPOSABLE_CHILD_NAMES: &[&str] = &[
    "caches",
    "cache",
    "code cache",
    "gpucache",
    "shadercache",
    "grshadercache",
    "dawncache",
    "dawngraphitecache",
    "dawnwebgpucache",
    "crashpad",
    "crash reports",
    "crashdumps",
    "temp",
    "tmp",
    "logs",
];

/// Upper bound on children inspected inside one slot entry.
const MAX_DISPOSABLE_CHILDREN: usize = 500;

pub(crate) fn is_disposable_child_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    DISPOSABLE_CHILD_NAMES.contains(&lower.as_str())
}

/// How a slot's entries may be offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotPolicy {
    /// Everything in this slot is a cache or rebuildable state: offer the entry
    /// whole.
    WholeDir,
    /// The slot holds configuration *files* (`Preferences`, `LaunchAgents`).
    /// A single entry is offered whole, and only where it was attributed to an
    /// installed app: a lone plist is not evidence that an app is gone.
    WholeFile,
    /// Offer only the listed paths inside the entry (relative components).
    FixedPaths(&'static [&'static [&'static str]]),
    /// Offer only first-level children whose names are allowlisted.
    DisposableChildren,
    /// Use the entry as evidence that the app existed, but offer nothing.
    EvidenceOnly,
}

impl SlotPolicy {
    /// Whether an unmatched entry in this slot can be orphan residue.
    ///
    /// This is the single place that says a configuration file is not orphan
    /// evidence, and that evidence-only slots (cookie jars, site storage,
    /// user scripts) never become delete targets.
    pub(crate) fn yields_orphans(self) -> bool {
        !matches!(self, SlotPolicy::WholeFile | SlotPolicy::EvidenceOnly)
    }
}

/// One `~/Library` slot and what it may offer.
pub(crate) struct SlotSpec {
    pub dir: &'static str,
    /// Only GUI apps write here, so an entry is evidence that a GUI app
    /// existed. Slots without it are candidates but never evidence on their
    /// own — a CLI tool or SDK writes bundle-id-named folders there too.
    pub evidence: bool,
    pub policy: SlotPolicy,
}

/// Sandboxed containers keep the app's data under `Data`. Only these fixed
/// paths are caches; `Data/Documents` and the rest are left alone.
const CONTAINER_CACHES: &[&[&str]] = &[
    &["Data", "Library", "Caches"],
    &["Data", "Library", "Logs"],
    &["Data", "tmp"],
];

/// Group containers have no `Data` prefix, and their `Application Support`
/// often holds shared databases, so only the cache/log directories qualify.
const GROUP_CONTAINER_CACHES: &[&[&str]] = &[&["Library", "Caches"], &["Library", "Logs"]];

/// The single slot table both producers read.
///
/// A whole-directory delete cannot spare a subtree, so only slots that hold
/// nothing but caches or rebuildable state are offered whole. Mixed slots
/// (`Application Support`, `Containers`, `Group Containers`) list allowlisted
/// children instead and never the entry itself.
pub(crate) static ORPHAN_SLOT_POLICIES: &[SlotSpec] = &[
    SlotSpec {
        dir: "Containers",
        evidence: true,
        policy: SlotPolicy::FixedPaths(CONTAINER_CACHES),
    },
    SlotSpec {
        dir: "Group Containers",
        evidence: true,
        policy: SlotPolicy::FixedPaths(GROUP_CONTAINER_CACHES),
    },
    // Window/restoration state only: an app recreates it on the next launch
    // and it holds no documents. This is why it stays whole while the slots
    // below (cookie jars, site storage) are narrowed or withheld — do not
    // downgrade it by symmetry.
    SlotSpec {
        dir: "Saved Application State",
        evidence: true,
        policy: SlotPolicy::WholeDir,
    },
    // Evidence that a GUI app existed, but the content itself may be user data
    // (site storage, user-written scripts, session cookies).
    SlotSpec {
        dir: "WebKit",
        evidence: true,
        policy: SlotPolicy::EvidenceOnly,
    },
    SlotSpec {
        dir: "Application Scripts",
        evidence: true,
        policy: SlotPolicy::EvidenceOnly,
    },
    SlotSpec {
        dir: "Cookies",
        evidence: true,
        policy: SlotPolicy::EvidenceOnly,
    },
    SlotSpec {
        dir: "Application Support",
        evidence: false,
        policy: SlotPolicy::DisposableChildren,
    },
    SlotSpec {
        dir: "Caches",
        evidence: false,
        policy: SlotPolicy::WholeDir,
    },
    // Cookie and HTTP session state (`Cookies.binarycookies`,
    // `httpstorages.sqlite`): the same class as `Cookies`, so it is evidence
    // only. The directory mixes that state with caches at file granularity and
    // cannot be narrowed to a subdirectory; offering it whole would log a live
    // app's user out.
    //
    // `evidence` stays false: turning it on would let this slot corroborate
    // orphans that were never reported before, and this round may only tighten.
    SlotSpec {
        dir: "HTTPStorages",
        evidence: false,
        policy: SlotPolicy::EvidenceOnly,
    },
    SlotSpec {
        dir: "Logs",
        evidence: false,
        policy: SlotPolicy::WholeDir,
    },
    // Configuration files: matched entries are offered as whole files (clearing
    // a preference file is a valid declutter), but a lone plist is not orphan
    // evidence, hence `WholeFile` rather than `WholeDir`.
    SlotSpec {
        dir: "Preferences",
        evidence: false,
        policy: SlotPolicy::WholeFile,
    },
    SlotSpec {
        dir: "LaunchAgents",
        evidence: false,
        policy: SlotPolicy::WholeFile,
    },
];

pub(crate) fn slot_spec(dir: &str) -> Option<&'static SlotSpec> {
    ORPHAN_SLOT_POLICIES.iter().find(|spec| spec.dir == dir)
}

/// One deletable path a slot entry is allowed to offer.
pub(crate) struct SlotTarget {
    pub path: PathBuf,
    /// `Some(name)` for a narrowed child (cache/log directory); `None` when
    /// the slot entry itself is offered whole.
    pub label: Option<String>,
}

/// Expand a slot entry into the delete targets its policy allows.
///
/// Mixed slots never yield their root: only allowlisted cache/log children
/// are listed. Anything unrecognised is left in place, so a layout this code
/// does not understand cannot turn into a data-loss delete. Every child is
/// canonicalised and re-checked against the entry, so a symlink or junction
/// cannot move the target outside the app's own directory.
pub(crate) fn slot_targets(entry: &Path, policy: SlotPolicy) -> Vec<SlotTarget> {
    match policy {
        SlotPolicy::EvidenceOnly => Vec::new(),
        // `WholeFile` behaves like `WholeDir` here; the caller decides whether
        // the entry must be a file or a directory.
        SlotPolicy::WholeDir | SlotPolicy::WholeFile => vec![SlotTarget {
            path: entry.to_path_buf(),
            label: None,
        }],
        SlotPolicy::FixedPaths(paths) => paths
            .iter()
            .filter_map(|parts| {
                let mut path = entry.to_path_buf();
                for part in *parts {
                    path.push(part);
                }
                let label = parts.last().copied().unwrap_or_default();
                is_within_root(entry, &path).then(|| SlotTarget {
                    path,
                    label: Some(label.to_string()),
                })
            })
            .collect(),
        SlotPolicy::DisposableChildren => {
            let Ok(read) = std::fs::read_dir(entry) else {
                return Vec::new();
            };
            read.filter_map(|child| child.ok())
                .take(MAX_DISPOSABLE_CHILDREN)
                .filter_map(|child| {
                    let name = child.file_name().to_string_lossy().to_string();
                    if !is_disposable_child_name(&name) {
                        return None;
                    }
                    let path = child.path();
                    is_within_root(entry, &path).then(|| SlotTarget {
                        path,
                        label: Some(name),
                    })
                })
                .collect()
        }
    }
}

/// True when `child` really resolves inside `root`.
///
/// `starts_with` only compares path text, so a symlinked or junctioned child
/// would pass while its target lives elsewhere. Canonicalising both sides and
/// reusing [`is_under`] keeps this decision identical to the scanner's exclude
/// checks and the executor's recheck. `child == root` is allowed for slots
/// offered whole; only paths that escape the root are rejected.
pub(crate) fn is_within_root(root: &Path, child: &Path) -> bool {
    let (Ok(root), Ok(child)) = (root.canonicalize(), child.canonicalize()) else {
        return false;
    };
    is_under(&child, &root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_matches_case_insensitively_and_exactly() {
        for name in [
            "Cache",
            "CACHES",
            "Code Cache",
            "GPUCache",
            "Crash Reports",
            "tmp",
            "Logs",
        ] {
            assert!(is_disposable_child_name(name), "{name} must be allowed");
        }
        for name in [
            "cache2",
            "My Cache",
            "cache ",
            "blob_storage",
            "CachedData",
            "CacheStorage",
            "saves",
            "documents",
            "Local Storage",
            "IndexedDB",
        ] {
            assert!(!is_disposable_child_name(name), "{name} must be refused");
        }
    }

    #[test]
    fn allowlist_stays_lowercase_and_name_only() {
        for name in DISPOSABLE_CHILD_NAMES {
            assert_eq!(*name, name.to_lowercase(), "{name} must be lowercase");
            assert!(
                !name.contains(['/', '\\']) && !name.contains(".."),
                "{name} must be a single directory name"
            );
            assert!(!name.trim().is_empty(), "empty allowlist entry");
        }
    }

    #[test]
    fn containment_rejects_siblings_and_accepts_the_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        let inside = root.join("Cache");
        let sibling = temp.path().join("root2");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(&sibling).unwrap();

        assert!(is_within_root(&root, &inside));
        assert!(is_within_root(&root, &root), "a whole-dir slot is in scope");
        assert!(!is_within_root(&root, &sibling));
        assert!(!is_within_root(&root, &temp.path().join("missing")));
    }

    #[test]
    fn slot_table_never_offers_mixed_roots() {
        for spec in ORPHAN_SLOT_POLICIES {
            let temp = tempfile::tempdir().unwrap();
            let entry = temp.path().join(spec.dir);
            std::fs::create_dir_all(entry.join("Cache")).unwrap();
            std::fs::create_dir_all(entry.join("saves")).unwrap();
            std::fs::create_dir_all(entry.join("Data").join("Library").join("Caches")).unwrap();

            let targets = slot_targets(&entry, spec.policy);
            let offers_root = targets.iter().any(|target| target.path == entry);
            match spec.policy {
                SlotPolicy::WholeDir | SlotPolicy::WholeFile => {
                    assert!(offers_root, "{}", spec.dir)
                }
                _ => assert!(!offers_root, "{} must not offer its root", spec.dir),
            }
            assert!(
                !targets.iter().any(|t| t.path.ends_with("saves")),
                "{} offered user data",
                spec.dir
            );
        }
    }

    #[test]
    fn file_slots_are_whole_files_and_never_orphan_evidence() {
        let files: Vec<&str> = ORPHAN_SLOT_POLICIES
            .iter()
            .filter(|spec| spec.policy == SlotPolicy::WholeFile)
            .map(|spec| spec.dir)
            .collect();
        assert_eq!(files, ["Preferences", "LaunchAgents"]);
        for spec in ORPHAN_SLOT_POLICIES {
            let expected = !matches!(
                spec.policy,
                SlotPolicy::WholeFile | SlotPolicy::EvidenceOnly
            );
            assert_eq!(spec.policy.yields_orphans(), expected, "{}", spec.dir);
        }
        // Cookie jars and HTTP session state are withheld, same as `Cookies`.
        for dir in ["Cookies", "HTTPStorages"] {
            assert_eq!(
                slot_spec(dir).expect("slot must exist").policy,
                SlotPolicy::EvidenceOnly,
                "{dir} must not be deletable"
            );
        }
    }

    #[test]
    fn slot_table_lists_every_name_the_policy_can_emit() {
        // Guards the table against a duplicated or misspelt slot name: each
        // entry must be reachable through `slot_spec`, and fixed paths must
        // stay non-empty and inside the entry.
        for spec in ORPHAN_SLOT_POLICIES {
            assert!(
                slot_spec(spec.dir).is_some_and(|found| found.dir == spec.dir),
                "{} is not reachable",
                spec.dir
            );
            assert!(
                ORPHAN_SLOT_POLICIES
                    .iter()
                    .filter(|other| other.dir == spec.dir)
                    .count()
                    == 1,
                "{} appears twice",
                spec.dir
            );
            if let SlotPolicy::FixedPaths(paths) = spec.policy {
                assert!(!paths.is_empty(), "{} has no fixed paths", spec.dir);
                for parts in paths {
                    assert!(!parts.is_empty(), "{} has an empty fixed path", spec.dir);
                }
            }
        }
    }
}
