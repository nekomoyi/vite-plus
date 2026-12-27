# Nu 0.116 binds buffer and place by name. Older versions pass an integer cursor.
def "nu-complete vp" [buffer: string, place: any] {
    let bin = ("__VP_EXE__" | %path expand --no-symlink)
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
