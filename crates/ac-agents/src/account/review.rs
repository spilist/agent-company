use super::{Binding, profile_directory, route, worker};

impl Binding {
    /// The effective configured model for a Codex profile or login, when readable.
    pub fn configured_model(&self) -> Option<String> {
        if self.agent != "codex" {
            return None;
        }
        let spec = worker(&self.agent)?;
        let dir = profile_directory(spec, &self.home, self.config.as_deref());
        route::model(
            &dir,
            self.route.as_ref().map(|route| route.profile.as_str()),
        )
    }
}
