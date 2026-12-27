# shell_integration_cwd_templates

## `VP_HOME=${workspace}/home VP_NU_VERSION=0.112.1 vp env setup --refresh`

VP_NU_VERSION keeps env.nu independent of the installed Nushell


## `vpt print-file home/env`

POSIX wrapper and native Bash and Zsh registration

```
#!/bin/sh
# Vite+ environment setup (https://viteplus.dev)
export VP_HOME="<workspace>/home"
__vp_bin="<workspace>/home/bin"
__vp_fallback="<workspace>/home/fallback-bin"
# Split PATH on ':' once; repeated `${PATH#*pattern}` stripping is super-linear on long PATHs.
# A function scopes zsh's option changes; other shells restore noglob and IFS explicitly.
__vp_dedupe_path() {
    __vp_ifs_set=${IFS+1}
    __vp_ifs=${IFS-}
    IFS=:
    __vp_glob=
    if [ -n "${ZSH_VERSION-}" ]; then
        setopt localoptions shwordsplit noglob
    else
        case $- in *f*) ;; *) set -f; __vp_glob=1 ;; esac
    fi
    __vp_new=
    # A non-empty sentinel last field keeps trailing empty entries consistent across shells.
    __vp_path="${PATH}:."
    for __vp_dir in $__vp_path; do
        case "$__vp_dir" in
            "$__vp_bin"|"$__vp_fallback") ;;
            *) __vp_new="${__vp_new}:${__vp_dir}" ;;
        esac
    done
    if [ -n "$__vp_ifs_set" ]; then IFS=$__vp_ifs; else unset IFS; fi
    [ -z "$__vp_glob" ] || set +f
    __vp_new="${__vp_new%:*}"
    PATH="${__vp_new#:}"
}
# Assigning a read-only IFS aborts dash and zsh, so probe it in a subshell first and fall back
# to stripping each copy with parameter expansion, which leaves IFS and shell options alone.
if (IFS=:) 2>/dev/null; then
    __vp_dedupe_path
else
    for __vp_dir in "$__vp_bin" "$__vp_fallback"; do
        while case ":${PATH}:" in *":${__vp_dir}:"*) true ;; *) false ;; esac; do
            __vp_tmp=":${PATH}:"
            __vp_before="${__vp_tmp%%":${__vp_dir}:"*}"
            __vp_before="${__vp_before#:}"
            __vp_after="${__vp_tmp#*":${__vp_dir}:"}"
            __vp_after="${__vp_after%:}"
            PATH="${__vp_before}${__vp_before:+${__vp_after:+:}}${__vp_after}"
        done
    done
fi
unset -f __vp_dedupe_path
export PATH="${__vp_bin}${PATH:+:${PATH}}:${__vp_fallback}"
unset __vp_bin __vp_fallback __vp_dir __vp_path __vp_new __vp_ifs __vp_ifs_set __vp_glob \
    __vp_tmp __vp_before __vp_after
hash -r 2>/dev/null || true

# Shell function wrapper: intercepts `vp env use` to eval its stdout,
# which sets/unsets VP_NODE_VERSION in the current shell session.
vp() {
    __vp_env_use=
    if [ "${1-}" = "env" ] && [ "${2-}" = "use" ]; then
        __vp_env_use=1
    elif [ "${1-}" = "-C" ] && [ "${3-}" = "env" ] && [ "${4-}" = "use" ]; then
        __vp_env_use=1
    else
        case "${1-}" in
            -C?*)
                if [ "${2-}" = "env" ] && [ "${3-}" = "use" ]; then
                    __vp_env_use=1
                fi
                ;;
        esac
    fi

    if [ -n "$__vp_env_use" ]; then
        unset __vp_env_use
        case " $* " in *" -h "*|*" --help "*) command vp "$@"; return; esac
        __vp_out="$(VP_ENV_USE_EVAL_ENABLE=1 VP_SHELL=sh command vp "$@")" || return $?
        eval "$__vp_out"
    else
        unset __vp_env_use
        command vp "$@" || return $?
        # Mode changes move executables between directories; discard cached command paths.
        hash -r 2>/dev/null || true
    fi
}

# The native hook registers vp, vpr and vpx, including before zsh compinit.
# Non-interactive zsh invocations source .zshenv, so skip spawning vp there
# unless completion is already initialized.
if [ -n "${BASH_VERSION-}" ] && type complete >/dev/null 2>&1; then
    eval "$(VP_COMPLETE=bash command vp 2>/dev/null)"
elif [ -n "${ZSH_VERSION-}" ]; then
    case "$-" in
        *i*) eval "$(VP_COMPLETE=zsh command vp 2>/dev/null)" ;;
        *)
            if type compdef >/dev/null 2>&1; then
                eval "$(VP_COMPLETE=zsh command vp 2>/dev/null)"
            fi
            ;;
    esac
fi
```

## `vpt print-file home/env.fish`

Fish wrapper and native completion registration

```
# Vite+ environment setup (https://viteplus.dev)
set -gx VP_HOME "<workspace>/home"
while set -l __vp_idx (builtin contains -i -- "<workspace>/home/bin" $PATH)
    set -e PATH[$__vp_idx]
end
while set -l __vp_idx (builtin contains -i -- "<workspace>/home/fallback-bin" $PATH)
    set -e PATH[$__vp_idx]
end
set -gx PATH "<workspace>/home/bin" $PATH "<workspace>/home/fallback-bin"

# Shell function wrapper: intercepts `vp env use` to eval its stdout,
# which sets/unsets VP_NODE_VERSION in the current shell session.
function vp
    set -l __vp_command_index 1
    if builtin test (builtin count $argv) -ge 1
        if builtin test "$argv[1]" = "-C"
            set __vp_command_index 3
        else if builtin string match -qr '^-C.+' -- "$argv[1]"
            set __vp_command_index 2
        end
    end
    set -l __vp_next_index (builtin math $__vp_command_index + 1)

    if builtin test (builtin count $argv) -ge $__vp_next_index; and builtin test "$argv[$__vp_command_index]" = "env"; and builtin test "$argv[$__vp_next_index]" = "use"
        if builtin contains -- -h $argv; or builtin contains -- --help $argv
            command vp $argv; return
        end
        set -lx VP_ENV_USE_EVAL_ENABLE 1
        set -lx VP_SHELL fish
        set -l __vp_out (command vp $argv); or return $status
        for __vp_command in $__vp_out
            builtin eval $__vp_command; or return $status
        end
        return 0
    else
        command vp $argv
    end
end

VP_COMPLETE=fish command vp 2>/dev/null | builtin source
```

## `vpt print-file home/env.nu`

Nushell wrapper and native completion for vp, vpr, and vpx

```
# Vite+ environment setup (https://viteplus.dev)
$env.VP_HOME = ("<workspace>/home" | %path expand --no-symlink)
$env.PATH = ($env.PATH | where { $in != "<workspace>/home/bin" and $in != "<workspace>/home/fallback-bin" } | %prepend "<workspace>/home/bin" | %append "<workspace>/home/fallback-bin")

# Shell function wrapper: intercepts `vp env use` to parse its stdout,
# which sets/unsets VP_NODE_VERSION in the current shell session.
def --env --wrapped vp [...args: string@"nu-complete vp"] {
    let command_args = if ($args | %length) >= 2 and $args.0 == "-C" {
        $args | %skip 2
    } else if ($args | %length) >= 1 and ($args.0 | %str starts-with "-C") and $args.0 != "-C" {
        $args | %skip 1
    } else {
        $args
    }
    if ($command_args | %length) >= 2 and $command_args.0 == "env" and $command_args.1 == "use" {
        if ("-h" in $args) or ("--help" in $args) {
            ^vp ...$args
            return
        }
        let out = (%with-env { VP_ENV_USE_EVAL_ENABLE: "1", VP_SHELL: "nu" } {
            ^vp ...$args
        })
        let lines = ($out | %lines)
        let exports = ($lines | where { $in =~ '^\$env\.' } | %parse '$env.{key} = "{value}"')
        let export_keys = ($exports | %get key? | %default [])
        # Exclude keys that also appear in exports: when vp emits `hide-env X` then
        # `$env.X = "v"` (e.g. `vp env use` with no args resolving from .node-version),
        # the set should win.
        let unsets = ($lines | where { $in =~ '^hide-env ' } | %parse 'hide-env {key}' | %get key? | %default [] | where { $in not-in $export_keys })
        if ($exports | %is-not-empty) {
            %load-env ($exports | %reduce -f {} {|it, acc| $acc | %insert $it.key $it.value})
        }
        for key in $unsets {
            if ($key in $env) { %hide-env $key }
        }
    } else {
        ^vp ...$args
    }
}

# Nu 0.116 binds buffer and place by name. Older versions pass an integer cursor.
def "nu-complete vp" [buffer: string, place: any] {
    let bin = ("<workspace>/home/bin/vp" | %path expand --no-symlink)
    if not ($bin | %path exists) { return null }
    let modern = (($place | %describe) starts-with "record")
    let result = if $modern {
        let words = if $place.target.start == $place.target.end and ($place.command | %last) != "" {
            $place.command | %append ""
        } else { $place.command }
        let index = (($words | %length) - 1 | %into string)
        %with-env { VP_COMPLETE: "nu", _VP_COMPLETE_INDEX: $index } {
            try { ^$bin -- ...$words | %complete }
        }
    } else {
        %with-env { VP_COMPLETE: "nu", COMP_LINE: $buffer, COMP_POINT: ($place | %into string) } {
            try { ^$bin -- | %complete }
        }
    }
    if $result == null or $result.exit_code != 0 or ($result.stdout | %is-empty) { return null }
    let items = ($result.stdout | %from json)
    if $modern {
        { options: { sort: false, filter: false }, completions: $items }
    } else { $items }
}

def "nu-complete vpr" [buffer: string, place: any] {
    nu-complete vp $buffer $place
}
export extern vpr [...args: string@"nu-complete vpr"]
export extern vpx [...args: string@"nu-complete vp"]
```

## `vpt print-file home/env.ps1`

PowerShell activation aliases the wrapper and registers native completion

```
# Vite+ environment setup (https://viteplus.dev)
$env:VP_HOME = '<workspace>/home'
$__vp_bin = '<workspace>/home/bin'
$__vp_fallback = '<workspace>/home/fallback-bin'
$env:PATH = @(
    $__vp_bin
    $env:PATH -split [IO.Path]::PathSeparator | Where-Object { $_ -and $_ -ne $__vp_bin -and $_ -ne $__vp_fallback }
    $__vp_fallback
) -join [IO.Path]::PathSeparator

# A script can propagate native failure through both $? and $LASTEXITCODE.
# A plain function returns $? = $true even when its native command fails.
Set-Alias vp (Join-Path $PSScriptRoot "vp.ps1")

# Register native completion without leaking changes into the caller.
$__vp_exe = Join-Path $__vp_bin 'vp'
$__vp_previous = $env:VP_COMPLETE, $global:LASTEXITCODE
try {
    $env:VP_COMPLETE = 'powershell'
    if ([IO.File]::Exists($__vp_exe)) {
        $__vp_hook = & $__vp_exe 2>$null | Out-String
        if ($__vp_hook) { Invoke-Expression $__vp_hook }
    }
} finally {
    $env:VP_COMPLETE, $global:LASTEXITCODE = $__vp_previous
}
```

## `vpt print-file home/vp.ps1`

PowerShell wrapper keeps global -C before env use and propagates the native exit code

```
# Vite+ PowerShell wrapper (https://viteplus.dev)
$__vp_bin = '<workspace>/home/bin'
# PowerShell consumes the first bare -- when calling a script. Recover its
# position from the caller's AST, without evaluating argument expressions again.
# The call stack also works on Windows PowerShell 5.1, which has no Statement.
$__vp_stack = @(Get-PSCallStack)
$__vp_command = $null
if ($__vp_stack.Count -gt 1) {
    $__vp_ast = $__vp_stack[1].InvocationInfo.MyCommand.ScriptBlock.Ast
    $__vp_line = $MyInvocation.ScriptLineNumber
    $__vp_column = $MyInvocation.OffsetInLine
    if ($__vp_ast) {
        $__vp_command = $__vp_ast.Find({ param($node)
            $node -is [System.Management.Automation.Language.CommandAst] -and
            $node.Extent.StartLineNumber -eq $__vp_line -and $node.Extent.StartColumnNumber -eq $__vp_column
        }, $true)
    }
}
if ($__vp_command) {
    $__vp_index = 0
    $__vp_elements = $__vp_command.CommandElements
    for ($__vp_i = 1; $__vp_i -lt $__vp_elements.Count; $__vp_i++) {
        $__vp_element = $__vp_elements[$__vp_i]
        # A preceding splat has an unknown length. Leave $args unchanged rather
        # than reading caller variables, which may have changed or belong to another scope.
        if ($__vp_element -is [System.Management.Automation.Language.VariableExpressionAst] -and $__vp_element.Splatted) {
            break
        }
        # Only a parameter AST can be consumed. After --%, the separator is literal.
        if ($__vp_element -is [System.Management.Automation.Language.CommandParameterAst] -and $__vp_element.Extent.Text -ceq '--') {
            if ($__vp_index -le $args.Count) {
                $__vp_arguments = [System.Collections.Generic.List[object]]::new()
                $__vp_arguments.AddRange($args)
                $__vp_arguments.Insert($__vp_index, '--')
                $args = $__vp_arguments.ToArray()
            }
            break
        }
        $__vp_index++
        if ($__vp_element -is [System.Management.Automation.Language.CommandParameterAst] -and $__vp_element.Argument) {
            $__vp_index++
        }
    }
}
$__vp_command_index = 0
if ($args.Count -ge 1) {
    if ($args[0] -eq "-C") {
        $__vp_command_index = 2
    } elseif ("$($args[0])" -like "-C?*") {
        $__vp_command_index = 1
    }
}
# Intercept `vp env use` to set/unset VP_NODE_VERSION in the current session.
if ($args.Count -ge ($__vp_command_index + 2) -and $args[$__vp_command_index] -eq "env" -and $args[$__vp_command_index + 1] -eq "use") {
    if ($args -contains "-h" -or $args -contains "--help") {
        & (Join-Path $__vp_bin "vp") @args
        exit $LASTEXITCODE
    }
    $previousEvalEnable = $env:VP_ENV_USE_EVAL_ENABLE
    $previousShell = $env:VP_SHELL
    $previousErrorActionPreference = $ErrorActionPreference
    try {
        $env:VP_ENV_USE_EVAL_ENABLE = "1"
        $env:VP_SHELL = "pwsh"
        # Windows PowerShell 5.1 treats native stderr as an error when redirected.
        $ErrorActionPreference = "Continue"
        $output = & (Join-Path $__vp_bin "vp") @args 2>&1 | ForEach-Object {
            if ($_ -is [System.Management.Automation.ErrorRecord]) {
                Write-Host $_.Exception.Message
            } else {
                $_
            }
        }
    } finally {
        $ErrorActionPreference = $previousErrorActionPreference
        $env:VP_ENV_USE_EVAL_ENABLE = $previousEvalEnable
        $env:VP_SHELL = $previousShell
    }
    if ($LASTEXITCODE -eq 0 -and $output) {
        Invoke-Expression ($output -join "`n")
    }
} else {
    & (Join-Path $__vp_bin "vp") @args
}
# Exits only this script, preserving the caller's session and native exit code.
exit $LASTEXITCODE
```
