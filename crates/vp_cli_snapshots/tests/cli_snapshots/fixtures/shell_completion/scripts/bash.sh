set -eu
eval "$(VP_COMPLETE=bash command vp)"
export PATH="$PWD/node_modules/.bin:$PATH"
check() {
    local COMP_LINE=$1 COMP_POINT=${#1} COMP_WORDBREAKS='=:'
    _vp_complete
    [[ " ${COMPREPLY[*]-} " == *" $2 "* ]] || {
        printf 'Failed %s -> %s\n' "$1" "${COMPREPLY[*]-}"
        exit 1
    }
}
check 'echo x && vp en' env
check 'vp run --fil' --filter
check 'vp run --filter we' web
check 'vp remove fix' fixture-lib
check 'vp exec fix' fixture-tool
check 'vpx fix' fixture-tool
check 'vpx -C dev scripts/se' scripts/seed.ts
check 'vp env default sys' system
check 'vp -C=apps/te' 'apps/team\ web/'
check 'vp -C "apps/te' 'apps/team web/'
check 'vp -C"apps/te' 'apps/team web/'
check 'vpr "check:t' 'check:types'
check 'vpx ./ap' './apps/'
check 'vpr check:t' types
check 'vpr web#check:l' local
check 'vpr -C "apps/team web" check:l' local
check 'vp -C apps/te' 'apps/team\ web/'
echo 'Bash completions passed'
