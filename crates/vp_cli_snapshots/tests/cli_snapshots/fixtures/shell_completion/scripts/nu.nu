source ../env.nu
$env.PATH = ($env.PATH | prepend ($env.PWD | path join node_modules .bin))
def check [line: string, expected: string] {
    let values = ($line | commandline complete | each { $in | str trim })
    if $expected not-in $values {
        error make { msg: $"Failed ($line) -> ($values)" }
    }
}
check 'ls | vp en' env
check 'vp run --fil' '--filter'
check 'vpr check:t' check:types
check 'vpr web#check:l' 'web#check:local'
check 'vpr -C "apps/team web" check:l' check:local
check 'vp -C apps/te' '"apps/team web/"'
check 'vpr 22' '22.10'
print 'Nushell completions passed'
