# Load before compinit to exercise deferred registration.
eval "$(VP_COMPLETE=zsh command vp)"
autoload -Uz compinit
compinit -i -D
_vp_deferred_compdef
export PATH="$PWD/node_modules/.bin:$PATH"

# Feed a single Tab through ZLE as ordinary command-line completion.
_vp_test() { unset 'compstate[vared]'; _main_complete }
zle -C vp-test complete-word _vp_test
bindkey '^I' vp-test
zle-line-init() { zle -U $'\t\n' }
zle -N zle-line-init
check() {
    local line=$1
    vared line || exit 1
    [[ ${(Q)line} == "$2" ]] || {
        print -r -- "Failed $1 -> $line"
        exit 1
    }
}
check 'vp en' 'vp env'
check 'vp run --fil' 'vp run --filter'
check 'vp run --filter we' 'vp run --filter web'
check 'vp remove fix' 'vp remove fixture-lib'
check 'vp exec fix' 'vp exec fixture-tool'
check 'vpx fix' 'vpx fixture-tool'
check 'vpx -C dev scripts/se' 'vpx -C dev scripts/seed.ts'
check 'vp env default sys' 'vp env default system'
check 'vpr check:t' 'vpr check:types'
check 'vpr web#check:l' 'vpr web#check:local'
check 'vpr -C "apps/team web" check:l' 'vpr -C apps/team web check:local'
check 'vp -C "apps/team web" build pack' 'vp -C apps/team web build package.json'
check 'vp -C apps/te' 'vp -C apps/team web'
print 'Zsh completions passed'
