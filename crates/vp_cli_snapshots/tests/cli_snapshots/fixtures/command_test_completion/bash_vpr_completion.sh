eval "$(VP_COMPLETE=bash command vp)"
check() {
    local COMP_LINE=$1 COMP_POINT=${2:-${#1}} COMP_WORDBREAKS='=:'
    _vp_complete
    printf '%s -> %s\n' "${COMP_LINE:0:COMP_POINT}" "${COMPREPLY[0]-no reply}"
}

check 'vpr review-'
check 'vpr -C web review-'
check 'vpr -Cweb review-'
check 'vpr -C=web review-'
check 'vpr -C web build' 9
check 'vpr -C=web build' 9
check 'vpr build -- -C web'
check 'vpr -C ~/web review-'
check 'vpr -C ./~/web review-'
check 'vpr -C ./#web review-'
check 'vpr -C "web" review-'
check 'vpr "-C=web" review-'
check 'vpr -C=web review- later' 18
