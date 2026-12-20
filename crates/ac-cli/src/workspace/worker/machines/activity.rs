use super::{BTreeMap, Machine, now};
impl Machine {
    pub(in crate::workspace) fn assigned(&self, task: &str) -> bool {
        self.agents
            .iter()
            .any(|a| a.running.iter().any(|id| id == task))
    }
    pub(in crate::workspace) fn activity(&self, linux: usize, complete: bool) -> String {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        let idle = if complete {
            "idle"
        } else {
            "assignment unknown"
        };
        for a in &self.agents {
            let state = match (a.running.len(), a.availability) {
                (0, "Fit") => format!("{idle} · available"),
                (0, reason) => format!("{idle} · {reason}"),
                (n, "Fit") => format!("{n} assigned"),
                (n, reason) => format!("{n} assigned · {reason}"),
            };
            groups.entry(state).or_default().push(a.label);
        }
        let mut parts = vec![self.host.clone()];
        if let Some(status) = self.peer_state {
            parts.push(status.into());
        }
        if let Some(f) = self.facts.as_ref().filter(|f| f.fresh) {
            if let Some(os) = &f.facts.os {
                parts.push(os.clone());
            }
            if f.facts.overloaded(now()) {
                parts.push("overloaded".into());
            }
        }
        let os = self
            .facts
            .as_ref()
            .filter(|f| f.fresh)
            .and_then(|f| f.facts.os.as_deref());
        if linux > 0
            && !super::super::generated::platform_admits(true, os == Some("linux"), os.is_some())
        {
            parts.push(format!("{linux} ready need Linux"));
        }
        parts.extend(
            groups
                .into_iter()
                .map(|(state, agents)| format!("{} {state}", agents.join(", "))),
        );
        parts.join(" · ")
    }
}
