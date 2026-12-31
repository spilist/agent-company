use super::shared::derive;
use std::{collections::BTreeMap, path::Path};

pub(super) fn apply_text(file: &Path, inputs: &BTreeMap<String, String>) -> String {
    let (machine, tailnet, main) = (
        inputs.get("MACHINE").cloned().unwrap_or_default(),
        inputs.get("TAILNET").cloned().unwrap_or_default(),
        inputs.get("MAIN").cloned().unwrap_or_default(),
    );
    let main = if main.is_empty() {
        machine.clone()
    } else {
        main
    };
    let derived: BTreeMap<&str, String> = derive(inputs).into_iter().collect();
    let mut out = format!("Settings file: {}\n", file.display());
    for (key, value) in &derived {
        out.push_str(&format!("{key}={value}\n"));
    }
    if !machine.is_empty() && !tailnet.is_empty() {
        out.push_str(&format!(
            "Overlord on this machine (OVERLORD_ALLOWED_LOGINS is the install input):\n  export OVERLORD_ALLOWED_LOGINS={}\n",
            inputs.get("COMMANDER_LOGIN").cloned().unwrap_or_default()
        ));
        if let Some(hosts) = derived
            .get("AC_TERMINAL_HOSTS")
            .filter(|hosts| !hosts.is_empty())
        {
            out.push_str(&format!(
                "Canonical terminal roster (AC_TERMINAL_HOSTS): {hosts}\n  On every host run `ac workspace init --terminal-hosts \"{hosts}\" --overlord-config FILE --replace-terminal-hosts`, apply FILE to its service, and restart Overlord.\n"
            ));
        }
    }
    out.push_str(&format!(
        "Other machines reach the workspace at https://{main}.{tailnet}/agent-company. Their worker prompt ENDPOINT line must name it."
    ));
    out
}
