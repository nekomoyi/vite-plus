_vp_complete() {
    local _bin="__VP_EXE__" _line _mode=
    COMPREPLY=()
    [[ -f "$_bin" && -x "$_bin" ]] || return 0
    while IFS= read -r _line; do
        if [[ -z "$_mode" ]]; then
            _mode=$_line
        else
            COMPREPLY[${#COMPREPLY[@]}]=$_line
        fi
    done <<< "$(VP_COMPLETE=bash _VP_COMP_LINE="$COMP_LINE" _VP_COMP_POINT="${COMP_POINT:-${#COMP_LINE}}" \
        _VP_BASH_V="${BASH_VERSINFO[0]-}" _VP_COMP_WORDBREAKS="${COMP_WORDBREAKS-=:}" "$_bin" -- 2>/dev/null)"
    if [[ "$(builtin type -t compopt 2>/dev/null)" == builtin ]]; then
        if [[ $_mode == nospace ]]; then builtin compopt -o nospace 2>/dev/null || :; fi
    elif [[ $_mode == space && $# -gt 0 && ${#COMPREPLY[@]} -eq 1 ]]; then
        COMPREPLY[0]="${COMPREPLY[0]} "
    fi
    return 0
}
if [[ "$(builtin type -t compopt 2>/dev/null)" == builtin ]]; then
    complete -F _vp_complete vp vpr vpx
else
    complete -o nospace -F _vp_complete vp vpr vpx
fi
