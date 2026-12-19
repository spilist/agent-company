use super::{BTreeMap, Machine, now};
impl Machine {
    pub(in crate::workspace) fn activity(&self, linux: usize) -> (usize, String) {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        let mut running = 0;
        for a in &self.agents {
            running += a.running;
            let state = match (a.running, a.availability) {
                (0, "Fit") => "idle · available".into(),
                (0, reason) => format!("idle · {reason}"),
                (n, "Fit") => format!("{n} running"),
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
        (running, parts.join(" · "))
    }
}
