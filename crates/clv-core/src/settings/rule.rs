use crate::category::CleanupCategory;
use crate::messages::RuleDescription;
use crate::models::{RiskLevel, TechStack};

/// Known cleanup targets relative to a project root or global cache.
#[derive(Debug, Clone)]
pub struct CleanupRule {
    pub relative: &'static str,
    pub stack: TechStack,
    pub risk: RiskLevel,
    pub category: CleanupCategory,
    pub description: RuleDescription,
    pub global: bool,
    /// Require a marker file under the detected project root (supports `*.ext` globs).
    pub requires_marker: Option<&'static str>,
    /// Name prefix (`cmake-build-`) or suffix pattern (`*.egg-info` → ends with `.egg-info`).
    pub relative_prefix: Option<&'static str>,
    /// Parent directory name must match (e.g. `vendor` for Ruby `vendor/bundle`).
    pub requires_parent: Option<&'static str>,
}

impl CleanupRule {
    pub const fn project(
        relative: &'static str,
        stack: TechStack,
        risk: RiskLevel,
        category: CleanupCategory,
        description: RuleDescription,
    ) -> Self {
        Self {
            relative,
            stack,
            risk,
            category,
            description,
            global: false,
            requires_marker: None,
            relative_prefix: None,
            requires_parent: None,
        }
    }

    pub const fn global(
        relative: &'static str,
        stack: TechStack,
        risk: RiskLevel,
        category: CleanupCategory,
        description: RuleDescription,
    ) -> Self {
        Self {
            relative,
            stack,
            risk,
            category,
            description,
            global: true,
            requires_marker: None,
            relative_prefix: None,
            requires_parent: None,
        }
    }

    pub const fn marker(self, marker: &'static str) -> Self {
        Self {
            requires_marker: Some(marker),
            ..self
        }
    }

    pub const fn prefix(self, prefix: &'static str) -> Self {
        Self {
            relative_prefix: Some(prefix),
            ..self
        }
    }

    pub const fn parent(self, name: &'static str) -> Self {
        Self {
            requires_parent: Some(name),
            ..self
        }
    }
}

/// Stable `R###` id used by `AppSettings::disabled_rule_ids`.
///
/// This lives in a hand-written file (not the generated enum file) so it
/// survives regeneration by `scripts/generate-rule-descriptions.py`. The id is
/// derived from the variant's position in `RuleDescription::ALL`, so appending
/// new rules can never shift or duplicate an existing id.
impl RuleDescription {
    pub fn id(self) -> String {
        let index = Self::ALL
            .iter()
            .position(|&variant| variant == self)
            .map_or(0, |index| index + 1);
        format!("R{index:03}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::Language;
    use std::collections::HashSet;

    #[test]
    fn rule_ids_are_unique_and_well_formed() {
        let ids: Vec<String> = RuleDescription::ALL.iter().map(|d| d.id()).collect();
        let unique: HashSet<&String> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "rule ids must be unique");
        for id in &ids {
            assert_eq!(id.len(), 4, "unexpected id: {id}");
            assert!(id.starts_with('R'), "unexpected id: {id}");
            assert!(
                id[1..].chars().all(|c| c.is_ascii_digit()),
                "unexpected id: {id}"
            );
        }
        assert_eq!(RuleDescription::R001.id(), "R001");
    }

    #[test]
    fn every_rule_uses_a_localized_generated_description() {
        // Descriptions must come from the generated/localized enum, not from a
        // hard-coded display string in the rule table.
        fn has_cjk(text: &str) -> bool {
            text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
        }

        let mut rules: Vec<&CleanupRule> = crate::settings::project_rules().iter().collect();
        rules.extend(crate::settings::global_cache_rules().iter());
        assert!(!rules.is_empty());
        for rule in rules {
            let zh = rule.description.text(Language::Zh);
            let en = rule.description.text(Language::En);
            assert!(!zh.is_empty() && !en.is_empty(), "{:?}", rule.description);
            assert!(!has_cjk(en), "English must be localized: {en}");
            assert_ne!(zh, en, "missing translation: {zh}");
        }
    }

    #[test]
    fn custom_rules_never_duplicate_builtin_rule_names() {
        use crate::scanner::effective_custom_rules;
        use crate::settings::CustomRule;

        let customs = vec![
            CustomRule {
                name: "dist".into(),
            }, // built-in project rule
            CustomRule {
                name: "DIST".into(),
            }, // case-insensitive duplicate
            CustomRule {
                name: "my-cache".into(),
            }, // genuinely custom
        ];
        let effective = effective_custom_rules(&customs, crate::settings::project_rules());
        assert_eq!(effective.len(), 1);
        assert_eq!(effective[0].normalized(), "my-cache");
    }
}
