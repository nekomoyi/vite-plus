VP_COMPLETE=fish command vp | builtin source
set -gx PATH "$PWD/node_modules/.bin" $PATH
function check
    set -l results (builtin complete -C "$argv[1]" | builtin string split -f1 \t)
    if not builtin contains -- "$argv[2]" $results
        echo "Failed $argv[1] -> $results"
        exit 1
    end
end
check 'vp en' env
check 'vp run --fil' --filter
check 'vp run --filter we' web
check 'vp remove fix' fixture-lib
check 'vp exec fix' fixture-tool
check 'vpx fix' fixture-tool
check 'vpx -C dev scripts/se' scripts/seed.ts
check 'vp env default sys' system
check 'vpr check:t' check:types
check 'vpr web#check:l' 'web#check:local'
check 'vpr -C "apps/team web" check:l' check:local
check 'vp -C apps/te' 'apps/team web/'
echo 'Fish completions passed'
