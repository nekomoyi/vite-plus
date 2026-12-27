_vp_complete() {
    local _bin="__VP_EXE__" row kind value mode flag
    [[ -f $_bin && -x $_bin ]] || return 0
    local -a rows descriptions values dirs tasks
    rows=("${(@f)$(VP_COMPLETE=zsh _VP_COMPLETE_INDEX=$((CURRENT - 1)) \
        _VP_COMP_QUOTE="${compstate[quote]-}" _VP_EXTGLOB="$options[extendedglob]" \
        "$_bin" -- "${(@)words[1,$CURRENT]}" 2>/dev/null)}")
    for row in "${rows[@]}"; do
        IFS=$'\t' read -r kind value mode flag <<< "$row"
        case $kind in
            __vp_files)
                [[ -z $flag ]] || compset -P "$flag"
                if [[ $mode == dirs ]]; then
                    _files -W "$value" -/
                else
                    _files -W "$value"
                fi
                return ;;
            describe) descriptions+=("$value") ;;
            value) values+=("$value") ;;
            task) tasks+=("$value") ;;
            dir) dirs+=("$value") ;;
        esac
    done
    (( $#tasks )) && compadd -Q -V tasks -a tasks
    (( $#values )) && compadd -Q -a values
    (( $#dirs )) && compadd -Q -qS / -a dirs
    (( $#descriptions )) && _describe 'command' descriptions
    return 0
}
if (( $+functions[compdef] )); then
    compdef _vp_complete vp vpr vpx
else
    autoload -Uz add-zsh-hook
    _vp_deferred_compdef() {
        (( $+functions[compdef] )) || return
        compdef _vp_complete vp vpr vpx
        add-zsh-hook -d precmd _vp_deferred_compdef
        unfunction _vp_deferred_compdef
    }
    add-zsh-hook precmd _vp_deferred_compdef
fi
