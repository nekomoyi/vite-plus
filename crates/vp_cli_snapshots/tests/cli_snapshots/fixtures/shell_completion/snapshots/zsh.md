# zsh

## `VP_COMPLETE=zsh _VP_COMPLETE_INDEX=1 vp -- vpr `

```
task    22.10
task    check:types
task    web#check:local
```

## `vpt mkdir -p node_modules/.bin`


## `vpt cp scripts/shadow.sh node_modules/.bin/vp`


## `vpt chmod +x node_modules/.bin/vp`


## `zsh -f scripts/zsh.zsh`

```
vp env
vp run --filter
vpr check:types
vpr web\#check:local
vpr -C "apps/team web" check:local
vp -C "apps/team web" build package.json
vp -C apps/team\ web
Zsh completions passed
```

## `vpt stat-file invoked --assert missing`

```
invoked: missing
```
