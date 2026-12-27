# nu

## `vpt mkdir -p node_modules/.bin`


## `vpt cp scripts/shadow.sh node_modules/.bin/vp`


## `vpt chmod +x node_modules/.bin/vp`


## `vpt cp scripts/shadow.sh node_modules/.bin/fixture-tool`


## `vpt chmod +x node_modules/.bin/fixture-tool`


## `vpt cp $VP_HOME/env.nu env.nu`


## `nu -n scripts/nu.nu`

```
Nushell completions passed
```

## `vpt stat-file invoked --assert missing`

```
invoked: missing
```
