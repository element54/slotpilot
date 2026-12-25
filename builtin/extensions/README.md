# Built-in themes

The themes built into SlotPilot besides the standard: Neon (`slotpilot-neon`), Scanner (`slotpilot-scanner`) and Masters of the Circuit (`slotpilot-masters-of-the-circuit`). Each folder is one extension package, named after its id; built-in ids start with `slotpilot-`, which no package in the data folder may take.

Every file in a theme's folder is built into the program: a release build embeds this folder, a debug build reads it from disk. A file at the top of this folder, like this README, belongs to no theme and is ignored.

- The format of a package: the handbook's page [Theme format](https://element54.github.io/slotpilot/latest/reference/theme-format.html), with the schema [`schemas/slotpilot.extension.v1.schema.json`](../../schemas/slotpilot.extension.v1.schema.json).
- How they are loaded and how to add one: [Built-in themes](../../docs/development/extensions.md#built-in-themes) in the developer docs.
