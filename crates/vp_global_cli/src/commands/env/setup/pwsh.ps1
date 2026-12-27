# Vite+ environment setup (https://viteplus.dev)
__ENV_EXPORTS__$__vp_bin = '__VP_BIN_WIN__'
$__vp_fallback = '__VP_FALLBACK_BIN_WIN__'
$env:PATH = @(
    $__vp_bin
    $env:PATH -split [IO.Path]::PathSeparator | Where-Object { $_ -and $_ -ne $__vp_bin -and $_ -ne $__vp_fallback }
    $__vp_fallback
) -join [IO.Path]::PathSeparator

# A script can propagate native failure through both $? and $LASTEXITCODE.
# A plain function returns $? = $true even when its native command fails.
Set-Alias vp (Join-Path $PSScriptRoot "vp.ps1")

# Register native completion without leaking changes into the caller.
$__vp_exe = Join-Path $__vp_bin '__VP_BINARY_NAME__'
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
