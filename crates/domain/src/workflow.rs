//! Recruitment workflow graphs. A published graph is frozen; applications point at one version.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageKind { Start, Normal, Selected, Deployed, Rejected, Withdrawn }

/// Conditions checked against live records before a candidate may enter a stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gate { DemandApproved, CapacityAvailable, PassportValid, PassportInOffice, InterviewPassed, MedicalFit, TrainingCompleted, VisaApproved, ContractSigned, TicketBooked }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoTask { pub title: String, pub due_days: i64 }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub key: String,
    pub name: String,
    pub kind: StageKind,
    #[serde(default)] pub x: f64,
    #[serde(default)] pub y: f64,
    #[serde(default)] pub sla_hours: Option<i64>,
    /// Candidate fields that must be filled in.
    #[serde(default)] pub required_fields: Vec<String>,
    /// Codes of document types that must be present and verified.
    #[serde(default)] pub required_documents: Vec<String>,
    #[serde(default)] pub gates: Vec<Gate>,
    #[serde(default)] pub tasks: Vec<AutoTask>,
    #[serde(default)] pub notify_candidate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op { Eq, Ne, Gte, Lte }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition { pub field: String, pub op: Op, pub value: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub from: String,
    pub to: String,
    pub label: String,
    #[serde(default)] pub requires_approval: bool,
    #[serde(default)] pub condition: Option<Condition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph { pub stages: Vec<Stage>, pub transitions: Vec<Transition> }

/// Facts a condition may look at.
pub const CONDITION_FIELDS: [&str; 5] = ["country", "gender", "age", "experience_years", "source"];

impl Graph {
    pub fn stage(&self, key: &str) -> Option<&Stage> {
        self.stages.iter().find(|s| s.key == key)
    }
    pub fn start(&self) -> Option<&Stage> {
        self.stages.iter().find(|s| s.kind == StageKind::Start)
    }
    pub fn transition(&self, from: &str, to: &str) -> Option<&Transition> {
        self.transitions.iter().find(|t| t.from == from && t.to == to)
    }
    /// Every problem that would stop this graph from being published.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut keys = HashSet::new();
        for s in &self.stages {
            if s.key.is_empty() || !s.key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
                out.push(format!("Stage “{}” needs a key made of lowercase letters, digits and underscores", s.name));
            }
            if s.name.trim().is_empty() { out.push("Every stage needs a name".into()); }
            if !keys.insert(s.key.as_str()) { out.push(format!("The key “{}” is used twice", s.key)); }
            if s.sla_hours.is_some_and(|h| h <= 0) { out.push(format!("The time limit of “{}” must be above zero", s.name)); }
            if s.kind == StageKind::Deployed {
                for g in [Gate::DemandApproved, Gate::CapacityAvailable] {
                    if !s.gates.contains(&g) { out.push(format!("“{}” is a deployment stage, so it must check that the demand is approved and has capacity", s.name)); break; }
                }
            }
        }
        if self.stages.iter().filter(|s| s.kind == StageKind::Start).count() != 1 { out.push("There must be exactly one start stage".into()); }
        if !self.stages.iter().any(|s| s.kind == StageKind::Deployed) { out.push("There must be at least one deployment stage".into()); }
        let mut pairs = HashSet::new();
        for t in &self.transitions {
            if !keys.contains(t.from.as_str()) || !keys.contains(t.to.as_str()) { out.push(format!("The move “{}” points at a stage that does not exist", t.label)); }
            if t.from == t.to { out.push(format!("The move “{}” leads back to the same stage", t.label)); }
            if !pairs.insert((&t.from, &t.to)) { out.push(format!("There are two moves from “{}” to “{}”", t.from, t.to)); }
            if let Some(c) = &t.condition && !CONDITION_FIELDS.contains(&c.field.as_str()) { out.push(format!("“{}” cannot be used in a condition", c.field)); }
        }
        if let Some(start) = self.start() {
            let mut seen = HashSet::from([start.key.as_str()]);
            let mut queue = vec![start.key.as_str()];
            while let Some(k) = queue.pop() {
                for t in self.transitions.iter().filter(|t| t.from == k) {
                    if seen.insert(&t.to) { queue.push(&t.to); }
                }
            }
            for s in &self.stages {
                if !seen.contains(s.key.as_str()) { out.push(format!("“{}” cannot be reached from the start", s.name)); }
            }
        }
        out
    }
}

/// Numbers compare as numbers, everything else as text. A missing fact never satisfies a condition.
pub fn holds(c: &Condition, facts: &BTreeMap<String, String>) -> bool {
    let Some(have) = facts.get(&c.field) else { return false };
    match (have.parse::<f64>(), c.value.parse::<f64>()) {
        (Ok(a), Ok(b)) => match c.op { Op::Eq => a == b, Op::Ne => a != b, Op::Gte => a >= b, Op::Lte => a <= b },
        _ => match c.op { Op::Eq => *have == c.value, Op::Ne => *have != c.value, Op::Gte => *have >= c.value, Op::Lte => *have <= c.value },
    }
}

/// The workflow every new organization starts with.
pub fn default_graph() -> Graph {
    use Gate::*;
    use StageKind::*;
    let steps: [(&str, &str, StageKind, i64, &[&str], &[Gate]); 12] = [
        ("registration", "Registration", Start, 48, &[], &[]),
        ("documents", "Document collection", Normal, 168, &[], &[]),
        ("screening", "Initial screening", Normal, 72, &["passport_scan"], &[PassportValid]),
        ("interview", "Interview", Normal, 168, &[], &[DemandApproved]),
        ("shortlisted", "Shortlisted", Normal, 72, &[], &[DemandApproved, InterviewPassed]),
        ("selected", "Selected", Selected, 72, &[], &[DemandApproved, CapacityAvailable]),
        ("medical", "Medical", Normal, 168, &[], &[DemandApproved]),
        ("training", "Training", Normal, 336, &[], &[MedicalFit]),
        ("visa", "Visa processing", Normal, 720, &["passport_scan"], &[DemandApproved, MedicalFit, PassportValid]),
        ("contract", "Contract", Normal, 120, &[], &[VisaApproved]),
        ("travel_ready", "Travel ready", Normal, 120, &[], &[VisaApproved, ContractSigned, TrainingCompleted]),
        ("deployed", "Deployed", Deployed, 0, &[], &[DemandApproved, CapacityAvailable, PassportValid, MedicalFit, VisaApproved, ContractSigned, TicketBooked]),
    ];
    let mut stages: Vec<Stage> = steps.iter().enumerate().map(|(i, (key, name, kind, sla, docs, gates))| Stage {
        key: (*key).into(), name: (*name).into(), kind: *kind,
        x: (i % 4) as f64 * 240.0, y: (i / 4) as f64 * 150.0,
        sla_hours: (*sla > 0).then_some(*sla), required_fields: vec![],
        required_documents: docs.iter().map(|d| (*d).into()).collect(), gates: gates.to_vec(), tasks: vec![], notify_candidate: i > 2,
    }).collect();
    let mut transitions: Vec<Transition> = steps.windows(2).map(|w| Transition { from: w[0].0.into(), to: w[1].0.into(), label: format!("Move to {}", w[1].1.to_lowercase()), requires_approval: false, condition: None }).collect();
    for (key, name, kind, x) in [("rejected", "Rejected", Rejected, 960.0), ("withdrawn", "Withdrawn", Withdrawn, 960.0)] {
        stages.push(Stage { key: key.into(), name: name.into(), kind, x, y: if kind == Rejected { 0.0 } else { 150.0 }, sla_hours: None, required_fields: vec![], required_documents: vec![], gates: vec![], tasks: vec![], notify_candidate: true });
        for s in &steps[..11] {
            transitions.push(Transition { from: s.0.into(), to: key.into(), label: if kind == Rejected { "Reject".into() } else { "Withdraw".into() }, requires_approval: false, condition: None });
        }
    }
    Graph { stages, transitions }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_graph_is_publishable() {
        assert_eq!(default_graph().problems(), Vec::<String>::new());
    }
    #[test]
    fn broken_graphs_are_explained() {
        let mut g = default_graph();
        g.transitions.retain(|t| t.to != "medical");
        assert!(g.problems().iter().any(|p| p.contains("cannot be reached")));
        let mut g = default_graph();
        if let Some(s) = g.stages.iter_mut().find(|s| s.key == "deployed") { s.gates.clear(); }
        assert!(g.problems().iter().any(|p| p.contains("demand is approved")), "deployment must always be gated");
        let mut g = default_graph();
        g.stages[1].kind = StageKind::Start;
        assert!(g.problems().iter().any(|p| p.contains("exactly one start")));
    }
    #[test]
    fn conditions() {
        let f = BTreeMap::from([("age".to_string(), "9".to_string()), ("country".into(), "QA".into())]);
        let c = |field: &str, op, v: &str| Condition { field: field.into(), op, value: v.into() };
        assert!(holds(&c("age", Op::Lte, "21"), &f), "compares as numbers, not text");
        assert!(holds(&c("country", Op::Eq, "QA"), &f));
        assert!(!holds(&c("gender", Op::Ne, "male"), &f), "missing facts never pass");
    }
}
