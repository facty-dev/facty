//! The artifact model: the typed JSON ontology, compiled in.
//!
//! Mirrors `src/facty/schema.py` so the signed bundles load unchanged.
//! Deserialization is the schema gate: required fields and types are checked
//! when a document enters the engine, and `schemars` derives the JSON Schema
//! from these same definitions, so the ontology cannot drift from the code
//! that enforces it.
//!
//! Polymorphic values are typed by construction: `Values` carries exactly one
//! of `valueString` / `valueBool` / `valueNum`, and `value()` is the only way
//! the engine reads them.

pub mod ost;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Ranking weights. Fixed by ADR-0003:
/// score = 0.6·claims_proven + 0.3·min(support,3)/3 + 0.1·prior.
pub const W_CLAIMS: f64 = 0.6;
pub const W_SUPPORT: f64 = 0.3;
pub const W_PRIOR: f64 = 0.1;

/// The polymorphic value trio shared by Facts, templates and conditions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Values {
    #[serde(
        rename = "valueString",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub value_string: Option<String>,
    #[serde(rename = "valueBool", default, skip_serializing_if = "Option::is_none")]
    pub value_bool: Option<bool>,
    #[serde(rename = "valueNum", default, skip_serializing_if = "Option::is_none")]
    pub value_num: Option<f64>,
}

impl Values {
    /// The present value as a JSON scalar, or `None` for an existence shape.
    pub fn value(&self) -> Option<Value> {
        if let Some(s) = &self.value_string {
            return Some(Value::String(s.clone()));
        }
        if let Some(b) = self.value_bool {
            return Some(Value::Bool(b));
        }
        if let Some(n) = self.value_num {
            return serde_json::Number::from_f64(n).map(Value::Number);
        }
        None
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Fact {
    pub id: String,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub subject: String,
    pub predicate: String,
    #[serde(flatten)]
    pub values: Values,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(
        rename = "observedAt",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub observed_at: Option<String>,
}

/// One premise of a rule, constraint or claim. `var` marks a bind-any
/// existence condition; `cmp` marks a comparison (lt/le/gt/ge), either
/// against the condition's own literal or another fact's value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Condition {
    pub subject: String,
    pub predicate: String,
    #[serde(flatten)]
    pub values: Values,
    #[serde(rename = "var", default, skip_serializing_if = "Option::is_none")]
    pub var: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmp: Option<String>,
    #[serde(
        rename = "compareToSubject",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub compare_to_subject: Option<String>,
    #[serde(
        rename = "compareToPredicate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub compare_to_predicate: Option<String>,
    #[serde(
        rename = "valueField",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub value_field: Option<String>,
}

/// The derived-fact blueprint inside a `derive` action (schema.py's
/// FactTemplate: a subdocument, never a Fact reference).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FactTemplate {
    pub id: String,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub subject: String,
    pub predicate: String,
    #[serde(flatten)]
    pub values: Values,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Action {
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fact: Option<FactTemplate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hypotheses: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<Question>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Rule {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
    #[serde(default)]
    pub when: Vec<Condition>,
    #[serde(default)]
    pub then: Vec<Action>,
    /// What the rule concludes, in one plain sentence, for a person reading a
    /// trace. Falls back to the rule id when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Why the conclusion follows, in plain language. This is authored next to
    /// the rule, signed with the bundle, and rendered verbatim — a trace should
    /// not require the reader to know what `when`/`then` means.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub because: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Hypothesis {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statement: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prior: Option<f64>,
    #[serde(default)]
    pub claims: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub killer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub horse_fate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mechanism: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<f64>,
    #[serde(rename = "prunedBy", default, skip_serializing_if = "Option::is_none")]
    pub pruned_by: Option<String>,
}

/// A constraint: `eliminate` prunes its hypothesis when `when` matches;
/// `support` adds one support point (optionally only when a hypothesis field
/// equals the constraint's literal value).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Constraint {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub hypothesis: String,
    #[serde(default)]
    pub when: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(flatten)]
    pub values: Values,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Question {
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub slot: String,
    #[serde(default)]
    pub mandatory: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(rename = "raisedBy", default, skip_serializing_if = "Option::is_none")]
    pub raised_by: Option<String>,
    #[serde(default)]
    pub discriminates: Vec<String>,
}

/// Lineage edge `fact ← rule ← facts` (the trace the engine emits).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Derivation {
    pub id: String,
    pub fact: String,
    pub rule: String,
    #[serde(default)]
    pub via: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Ranking {
    pub hypothesis: String,
    pub status: String,
    pub score: f64,
    #[serde(rename = "claimsProven")]
    pub claims_proven: f64,
    pub support: f64,
    pub prior: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Verdict {
    pub id: String,
    pub case: String,
    pub phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<String>,
    pub ranking: Vec<Ranking>,
    pub questions: Vec<String>,
    #[serde(
        rename = "recommendedTest",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub recommended_test: Option<String>,
    pub trace: Vec<String>,
}

/// The `@type` discriminator of a JSON-LD document, if present.
pub fn doc_type(doc: &Value) -> Option<&str> {
    doc.get("@type").and_then(Value::as_str)
}

fn tagged(mut value: Value, tag: &str) -> Value {
    if let Some(object) = value.as_object_mut() {
        object.insert("@type".into(), Value::String(tag.into()));
    }
    value
}

impl Fact {
    /// The committed artifact shape: `@type` re-attached at the boundary.
    pub fn to_doc(&self) -> Value {
        tagged(serde_json::to_value(self).expect("fact serializes"), "Fact")
    }
}

impl Derivation {
    /// The committed artifact shape: `@type` re-attached at the boundary.
    pub fn to_doc(&self) -> Value {
        tagged(
            serde_json::to_value(self).expect("derivation serializes"),
            "Derivation",
        )
    }
}

impl Question {
    /// The committed artifact shape. `tag` is "OpenQuestion" for runtime
    /// questions and "Question" for pack-level ones.
    pub fn to_doc(&self, tag: &str) -> Value {
        tagged(
            serde_json::to_value(self).expect("question serializes"),
            tag,
        )
    }
}

impl Verdict {
    /// The committed artifact shape: `@type` tags on the verdict and on each
    /// ranking entry, matching `schema.py`'s Verdict/Ranking classes. The
    /// structs carry the content; the discriminator is re-attached here, the
    /// single boundary where a verdict becomes a document.
    pub fn to_doc(&self) -> Value {
        let mut doc = tagged(
            serde_json::to_value(self).expect("verdict serializes"),
            "Verdict",
        );
        if let Some(ranking) = doc.get_mut("ranking").and_then(Value::as_array_mut) {
            for entry in ranking {
                if let Some(object) = entry.as_object_mut() {
                    object.insert("@type".into(), Value::String("Ranking".into()));
                }
            }
        }
        doc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_typed_and_exclusive() {
        let v: Values = serde_json::from_str(r#"{"valueNum": 4200, "confidence": 0.95}"#).unwrap();
        assert_eq!(v.value(), Some(serde_json::json!(4200.0)));

        let f: Fact = serde_json::from_str(
            r#"{"@type":"Fact","id":"f01","type":"case","subject":"claim",
                "predicate":"estimatedDamage","valueNum":4200,
                "confidence":0.95,"source":"evidence/claim-form.txt"}"#,
        )
        .unwrap();
        assert_eq!(f.id, "f01");
        assert_eq!(f.values.value(), Some(serde_json::json!(4200.0)));
        // round-trip keeps the value trio flat; `@type` is re-attached at the
        // artifact boundary (see `Verdict::to_doc`), not carried in the struct.
        let back: Value = serde_json::to_value(&f).unwrap();
        assert_eq!(back["valueNum"], 4200.0);
        assert!(back.get("valueString").is_none());
        assert!(back.get("@type").is_none());
    }

    #[test]
    fn missing_required_field_is_an_error() {
        // `predicate` is required by the ontology; the compiler-side gate
        // rejects the document instead of silently defaulting it.
        let r: Result<Fact, _> =
            serde_json::from_str(r#"{"@type":"Fact","id":"f","subject":"s","valueBool":true}"#);
        assert!(r.is_err());
    }

    #[test]
    fn verdict_doc_carries_type_tags() {
        let verdict = Verdict {
            id: "verdict-case-1".into(),
            case: "case".into(),
            phase: "1".into(),
            winner: Some("H1".into()),
            ranking: vec![Ranking {
                hypothesis: "H1".into(),
                status: "open".into(),
                score: 0.95,
                claims_proven: 1.0,
                support: 0.0,
                prior: 0.5,
            }],
            questions: vec![],
            recommended_test: None,
            trace: vec![],
        };
        let doc = verdict.to_doc();
        assert_eq!(doc["@type"], "Verdict");
        assert_eq!(doc["ranking"][0]["@type"], "Ranking");
        assert_eq!(doc["ranking"][0]["score"], 0.95);
    }

    #[test]
    fn schema_is_derivable_from_the_same_types() {
        let schema = schemars::schema_for!(Fact);
        let json = serde_json::to_value(&schema).unwrap();
        assert!(json["properties"].get("subject").is_some());
    }
}
