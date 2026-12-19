# Managed Pi worker assets

These files are installed by `ac worker install-pi` for Pi 1.10.0. The model
manifest follows the opengateway Pi guide and is pinned to the Eco model. The
subagent extension and four agents come from Pi 1.10.0's MIT-licensed examples;
`agents.ts` is changed to ignore project agents, so a checkout cannot replace a
worker agent or its model. `extensions/ac-policy.ts` is ac's request lease and
429 cooldown boundary. The installer records the exact SHA-256 digests it owns.
TypeScript sources have a `.txt` name because this repository permits newly
authored executable source only in Rust or its Svelte boundary; the installer
restores the `.ts` names in Pi's directory.
