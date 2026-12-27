function __vp_complete
    builtin set -l bin "__VP_EXE__"
    builtin test -f "$bin"; and builtin test -x "$bin"; or return
    builtin set -l raw 0
    builtin set -l words (builtin commandline -xpc 2>/dev/null)
    or begin
        builtin set words (builtin commandline -opc)
        builtin set raw 1
    end
    builtin set -l current (builtin commandline -ct)
    VP_COMPLETE=fish _VP_FISH_RAW=$raw _VP_COMPLETE_INDEX=(builtin count $words) "$bin" -- $words "$current" 2>/dev/null
end
builtin complete -c vp -c vpr -c vpx --keep-order --exclusive --arguments '(__vp_complete)'
