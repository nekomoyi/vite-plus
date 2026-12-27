autoload -Uz compinit
compinit -i -D
. "$VP_HOME/env"

# Capture the candidates passed to Zsh instead of opening its interactive menu.
compadd() {
    print -rl -- "${(@P)argv[-1]}"
}

words=(vp run review-)
CURRENT=3
${=_comps[vp]}
words=(vpr -C web review-)
CURRENT=4
${=_comps[vpr]}

# The engine only receives the prefix through CURRENT. A task after the
# cursor must not turn directory completion into task completion.
_files() {
    [[ $1 == -W && $2 == "$PWD" && $3 == -/ ]] || exit 1
    print -r -- "directory at cursor $CURRENT"
}
words=(vpr -C we review-)
CURRENT=3
${=_comps[vpr]}
