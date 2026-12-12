//! Lexical skill-routing primitives.
//!
//! Two consumers share this module:
//! - the evaluation harness (`omnesagent-eval`), which scores Tier-2 trigger
//!   routing and flags near-duplicate descriptions across the skill catalog;
//! - the `SkillCreator` authoring gate (`omnesagent-runtime`), which refuses to
//!   write an auto-generated skill whose description collides with an existing
//!   one.
//!
//! Everything here is deterministic, offline, and dependency-free (std only) by
//! design (ADR-I4): it gates self-authored skills and runs in CI, so it must not
//! require network access, embeddings, or model calls. The algorithm mirrors the
//! reference implementation in `tools/run-evals.js` (single source of truth for
//! Tier-2 routing) so the Rust gate and the JS runner agree on collisions.

use std::collections::HashMap;

/// Cosine-similarity threshold (two skill descriptions) at or above which the
/// pair is a hard routing collision — an error that blocks the write.
pub const COLLISION_ERROR: f64 = 0.75;

/// Cosine-similarity threshold at or above which two descriptions overlap
/// enough to warn about, but not to fail.
pub const COLLISION_WARN: f64 = 0.50;

/// A skill's routing identity: its name and its description.
#[derive(Debug, Clone)]
pub struct SkillDescription {
    pub name: String,
    pub description: String,
}

impl SkillDescription {
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
        }
    }
}

/// Severity of a description collision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollisionLevel {
    /// `>= COLLISION_WARN` but `< COLLISION_ERROR`.
    Warn,
    /// `>= COLLISION_ERROR`.
    Error,
}

/// A near-duplicate pair of skill descriptions.
#[derive(Debug, Clone)]
pub struct Collision {
    pub left: String,
    pub right: String,
    pub similarity: f64,
    pub level: CollisionLevel,
}

/// A skill ranked against a prompt, highest score first.
#[derive(Debug, Clone)]
pub struct RankedSkill {
    pub name: String,
    pub score: f64,
}

struct Doc {
    name: String,
    tf: HashMap<String, f64>,
}

/// A TF-IDF index over a set of skill descriptions. Skill *name* tokens are
/// weighted 2x so a skill whose name names the task ranks above one that only
/// mentions it in prose.
pub struct Catalog {
    docs: Vec<Doc>,
    idf: HashMap<String, f64>,
    n: f64,
}

/// Tokenize every skill's `name` (2x weight) + `description` and precompute the
/// idf table. Mirrors `buildCorpus` in `tools/run-evals.js`.
pub fn build_catalog(skills: &[SkillDescription]) -> Catalog {
    let mut docs: Vec<Doc> = Vec::with_capacity(skills.len());
    let mut df: HashMap<String, usize> = HashMap::new();

    for skill in skills {
        let name_tokens = tokenize(&skill.name.replace('-', " "));
        let mut tokens = name_tokens.clone();
        tokens.extend(name_tokens);
        tokens.extend(tokenize(&skill.description));
        let tf = term_freq(&tokens);
        for term in tf.keys() {
            *df.entry(term.clone()).or_insert(0) += 1;
        }
        docs.push(Doc {
            name: skill.name.clone(),
            tf,
        });
    }

    let n = docs.len() as f64;
    let idf = df
        .into_iter()
        .map(|(term, freq)| (term, (1.0 + n / (1.0 + freq as f64)).ln()))
        .collect();

    Catalog { docs, idf, n }
}

impl Catalog {
    /// The number of skills in the catalog.
    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// Skill names in insertion order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.docs.iter().map(|d| d.name.as_str())
    }

    /// Cosine similarity between the descriptions of two skills, or `0.0` when
    /// either name is absent from the catalog.
    pub fn similarity(&self, left: &str, right: &str) -> f64 {
        let (Some(a), Some(b)) = (self.doc_of(left), self.doc_of(right)) else {
            return 0.0;
        };
        cosine(&self.weight(a), &self.weight(b))
    }

    /// Every near-duplicate pair, in catalog order.
    pub fn collisions(&self) -> Vec<Collision> {
        let mut out = Vec::new();
        for i in 0..self.docs.len() {
            for j in (i + 1)..self.docs.len() {
                let sim = cosine(&self.weight(&self.docs[i]), &self.weight(&self.docs[j]));
                let level = if sim >= COLLISION_ERROR {
                    CollisionLevel::Error
                } else if sim >= COLLISION_WARN {
                    CollisionLevel::Warn
                } else {
                    continue;
                };
                out.push(Collision {
                    left: self.docs[i].name.clone(),
                    right: self.docs[j].name.clone(),
                    similarity: sim,
                    level,
                });
            }
        }
        out
    }

    /// Rank every skill against `prompt`, highest cosine score first. Ties keep
    /// catalog order (stable sort).
    pub fn rank(&self, prompt: &str) -> Vec<RankedSkill> {
        let prompt_vec = self.weight_tf(&term_freq(&tokenize(prompt)));
        let mut scored: Vec<RankedSkill> = self
            .docs
            .iter()
            .map(|doc| RankedSkill {
                name: doc.name.clone(),
                score: cosine(&prompt_vec, &self.weight(doc)),
            })
            .collect();
        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        scored
    }

    /// Index of the highest-scoring skill for `prompt` plus its score.
    pub fn top(&self, prompt: &str) -> Option<RankedSkill> {
        self.rank(prompt).into_iter().next()
    }

    fn doc_of(&self, name: &str) -> Option<&Doc> {
        self.docs.iter().find(|d| d.name == name)
    }

    fn weight(&self, doc: &Doc) -> HashMap<String, f64> {
        self.weight_tf(&doc.tf)
    }

    fn weight_tf(&self, tf: &HashMap<String, f64>) -> HashMap<String, f64> {
        tf.iter()
            .map(|(term, freq)| (term.clone(), freq * self.idf_of(term)))
            .collect()
    }

    fn idf_of(&self, term: &str) -> f64 {
        self.idf
            .get(term)
            .copied()
            .unwrap_or_else(|| (1.0 + self.n).ln())
    }
}

/// Terminal word list — grammar words that carry no routing signal.
fn is_stop_word(token: &str) -> bool {
    matches!(
        token,
        "a" | "an"
            | "and"
            | "any"
            | "are"
            | "as"
            | "at"
            | "be"
            | "before"
            | "by"
            | "for"
            | "from"
            | "in"
            | "into"
            | "is"
            | "it"
            | "its"
            | "my"
            | "need"
            | "needs"
            | "of"
            | "on"
            | "or"
            | "our"
            | "so"
            | "that"
            | "the"
            | "them"
            | "this"
            | "to"
            | "use"
            | "want"
            | "we"
            | "when"
            | "with"
            | "you"
            | "your"
            | "help"
            | "me"
            | "i"
    )
}

/// Two-character domain acronyms that survive the length filter.
fn is_short_term(token: &str) -> bool {
    matches!(token, "ui" | "ux" | "ci" | "cd" | "pr" | "db" | "qa")
}

/// Map clipped forms users type onto the canonical long form used in
/// descriptions, before stemming, so both registers stem identically.
fn canonical_alias(token: &str) -> &str {
    match token {
        "doc" | "docs" => "document",
        "config" | "configs" => "configuration",
        "auth" | "authentication" => "authenticate",
        "repo" | "repos" => "repository",
        "dep" | "deps" => "dependency",
        other => other,
    }
}

/// Light suffix stripping so related forms cluster ("conflicts"/"conflict",
/// "branching"/"branch", "architectural"/"architecture"). Not a real stemmer.
/// Mirrors `stem` in `tools/run-evals.js`; tokens are lowercased ASCII after
/// [`tokenize`], so byte lengths match the reference's UTF-16 lengths.
pub fn stem(token: &str) -> String {
    let mut t = token.to_string();

    // Latinate nominalizations fold to the verb's stem: "-ification" nouns are
    // built on "-ify" verbs ("specification"/"specify", "verification"/"verify"),
    // so they lose "-ications?" and gain "i" rather than colliding with an
    // unrelated word ("specification"/"specific"). Checked first so it wins over
    // "-ation".
    if t.len() > 10 && (t.ends_with("ifications") || t.ends_with("ication")) {
        let cut = if t.ends_with("ifications") { 8 } else { 7 };
        t.truncate(t.len() - cut);
        t.push('i');
    }

    for suf in ["ally", "ing", "ations", "ation", "ed", "es", "al"] {
        if t.len() > suf.len() + 3 && t.ends_with(suf) {
            t.truncate(t.len() - suf.len());
            break;
        }
    }

    if t.len() > 3 && t.ends_with('s') && !t.ends_with("ss") {
        t.truncate(t.len() - 1);
    }
    if t.len() > 4 && t.ends_with('e') {
        t.truncate(t.len() - 1);
    }
    // Collapse a doubled trailing consonant left by "-ing"/"-ed" ("committ" ->
    // "commit").
    if t.len() > 4 {
        let bytes = t.as_bytes();
        let last = bytes[t.len() - 1];
        if last == bytes[t.len() - 2] && !matches!(last, b'a' | b'e' | b'i' | b'o' | b'u') {
            t.truncate(t.len() - 1);
        }
    }
    // Normalize a trailing "y" so "simplify"/"simplifies"/"simplified" cluster.
    if t.len() > 3 && t.ends_with('y') {
        t.truncate(t.len() - 1);
        t.push('i');
    }

    t
}

/// Lowercase, replace every non `[a-z0-9\s-]` run character with a space, split
/// on whitespace/hyphens, drop stop words and 1-2 char noise (except
/// [`is_short_term`]), then alias + stem. Mirrors `tokenize` in
/// `tools/run-evals.js`.
pub fn tokenize(text: &str) -> Vec<String> {
    let cleaned: String = text
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect();

    cleaned
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|t| !t.is_empty())
        .filter(|t| (t.len() > 2 || is_short_term(t)) && !is_stop_word(t))
        .map(|t| stem(canonical_alias(t)))
        .collect()
}

fn term_freq(tokens: &[String]) -> HashMap<String, f64> {
    let mut tf: HashMap<String, f64> = HashMap::new();
    for token in tokens {
        *tf.entry(token.clone()).or_insert(0.0) += 1.0;
    }
    tf
}

fn cosine(a: &HashMap<String, f64>, b: &HashMap<String, f64>) -> f64 {
    let mut dot = 0.0;
    let mut norm_a = 0.0;
    let mut norm_b = 0.0;
    for (term, weight) in a {
        norm_a += weight * weight;
        if let Some(other) = b.get(term) {
            dot += weight * other;
        }
    }
    for weight in b.values() {
        norm_b += weight * weight;
    }
    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    dot / (norm_a.sqrt() * norm_b.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stem_folds_documented_forms() {
        assert_eq!(stem("documentation"), "document");
        assert_eq!(stem("conflicts"), "conflict");
        assert_eq!(stem("branching"), "branch");
        assert_eq!(stem("specifications"), "specifi");
        assert_eq!(stem("simplify"), "simplifi");
    }

    #[test]
    fn tokenize_drops_stopwords_and_applies_aliases() {
        assert_eq!(tokenize("Use the docs"), vec!["document".to_string()]);
        assert!(tokenize("a an the of").is_empty());
    }

    #[test]
    fn tokenize_keeps_short_domain_terms() {
        let tokens = tokenize("CI CD PR review");
        assert!(tokens.contains(&"ci".to_string()));
        assert!(tokens.contains(&"cd".to_string()));
        assert!(tokens.contains(&"pr".to_string()));
    }

    #[test]
    fn identical_descriptions_collide_at_error_level() {
        let catalog = build_catalog(&[
            SkillDescription::new("deploy-service", "Deploy the service to production."),
            SkillDescription::new("deploy-service", "Deploy the service to production."),
        ]);
        let collisions = catalog.collisions();
        assert_eq!(collisions.len(), 1);
        assert_eq!(collisions[0].level, CollisionLevel::Error);
        assert!((collisions[0].similarity - 1.0).abs() < 1e-9);
    }

    #[test]
    fn unrelated_descriptions_do_not_collide() {
        let catalog = build_catalog(&[
            SkillDescription::new("deploy-service", "Deploy the service to production."),
            SkillDescription::new("write-poetry", "Compose rhyming verse about the sea."),
        ]);
        assert!(catalog.collisions().is_empty());
        assert!(catalog.similarity("deploy-service", "write-poetry") < COLLISION_WARN);
    }

    #[test]
    fn similarity_is_symmetric_and_zero_for_missing_names() {
        let catalog = build_catalog(&[
            SkillDescription::new("a", "database migrations and schema changes"),
            SkillDescription::new("b", "database migration tooling"),
        ]);
        let ab = catalog.similarity("a", "b");
        let ba = catalog.similarity("b", "a");
        assert!((ab - ba).abs() < f64::EPSILON);
        assert_eq!(catalog.similarity("a", "missing"), 0.0);
    }

    #[test]
    fn rank_puts_the_best_match_first() {
        let catalog = build_catalog(&[
            SkillDescription::new("database-migrations", "Create and apply database migrations."),
            SkillDescription::new("code-review", "Review pull requests for correctness."),
        ]);
        let ranked = catalog.rank("apply the database migration");
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].name, "database-migrations");
        assert!(ranked[0].score > 0.0);
        assert!(ranked[0].score >= ranked[1].score);
    }

    #[test]
    fn rank_returns_zero_score_when_nothing_matches() {
        let catalog = build_catalog(&[SkillDescription::new(
            "code-review",
            "Review pull requests.",
        )]);
        let ranked = catalog.rank("zzzz qqqq");
        assert_eq!(ranked[0].score, 0.0);
    }

    #[test]
    fn name_tokens_outweigh_description_only_mentions() {
        // "migrations" appears in both descriptions, but only one skill is named
        // for it; the name weight (2x) must decide the ranking.
        let catalog = build_catalog(&[
            SkillDescription::new("database-migrations", "Manage schema changes."),
            SkillDescription::new("release-notes", "Document database migrations in notes."),
        ]);
        let ranked = catalog.rank("database migrations");
        assert_eq!(ranked[0].name, "database-migrations");
    }
}
