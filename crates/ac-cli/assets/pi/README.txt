# Managed Pi worker assets

These files are installed by `ac worker install-pi` for Pi 1.10.0. The policy
extension registers opengateway with the model Settings chose for the start. The
subagent extension and four agents come from Pi 1.10.0's MIT-licensed examples;
`agents.ts` is changed to ignore project agents, so a checkout cannot replace a
worker agent or its model. `extensions/ac-policy.ts` is ac's request lease and
429 cooldown boundary. The installer records the exact SHA-256 digests it owns.
TypeScript and Markdown sources have a `.txt` name because they are literal
installed assets rather than repository source or documentation; the installer
restores the `.ts` and `.md` names in Pi's directory.
