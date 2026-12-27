let path = $env.PATH | where { not ($in | path join fish | path exists) }
let script = 'source env.nu; ["vp " "vpr "] | each { $in | commandline complete } | to json --raw'
def query [path, script] {
    let result = with-env { PATH: $path } { ^$nu.current-exe -n -c $script | complete }
    if $result.exit_code != 0 { error make { msg: $"completion failed: ($result.stderr)" } }
    $result.stdout | from json
}
let native = query $path $script
if "env" not-in $native.0 or "--filter" not-in $native.1 {
    error make { msg: $"missing native completions: ($native)" }
}
mv bin/vp bin/vp-disabled
for values in (query $path $script) {
    if "env.nu" not-in $values {
        error make { msg: $"missing file fallback: ($values)" }
    }
}
print "Nushell completer checks without fish passed"
