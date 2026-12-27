$ErrorActionPreference = 'Stop'
$global:LASTEXITCODE = 42
$env:VP_COMPLETE = 'saved'
$env:_VP_COMPLETE_INDEX = '99'
$env:_VP_PWSH_RAW_CUR = 'saved'
. (Join-Path $env:VP_HOME 'env.ps1')
$env:PATH = "$PWD/node_modules/.bin" + [IO.Path]::PathSeparator + $env:PATH
function Check-Completion($line, $expected, $kind) {
    $results = (TabExpansion2 $line $line.Length).CompletionMatches
    if (-not ($results | Where-Object { $_.CompletionText -ceq $expected -and $_.ResultType -eq $kind })) {
        throw "Failed $line -> $($results.CompletionText)"
    }
}
Check-Completion 'vp en' env Command
Check-Completion 'vp run --fil' --filter ParameterName
Check-Completion 'vp run --filter we' web ParameterValue
Check-Completion 'vp remove fix' fixture-lib ParameterValue
Check-Completion 'vp exec fix' fixture-tool ParameterValue
Check-Completion 'vpx fix' fixture-tool ParameterValue
Check-Completion 'vpx -C dev scripts/se' scripts/seed.ts ProviderItem
Check-Completion 'vp env default sys' system ParameterValue
Check-Completion 'vpr.cmd check:t' check:types ParameterValue
Check-Completion 'vpr check:t' check:types ParameterValue
Check-Completion 'vpr web#check:l' "'web#check:local'" ParameterValue
Check-Completion 'vpr -C "apps/team web" check:l' check:local ParameterValue
Check-Completion 'vp -C apps/te' "'apps/team web/'" ProviderContainer
Check-Completion 'vp build pack' package.json ProviderItem
if ($global:LASTEXITCODE -ne 42 -or $env:VP_COMPLETE -ne 'saved' -or $env:_VP_COMPLETE_INDEX -ne '99' -or $env:_VP_PWSH_RAW_CUR -ne 'saved') {
    throw 'Completion leaked state'
}
'PowerShell completions passed'
