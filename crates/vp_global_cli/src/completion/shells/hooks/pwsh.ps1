Register-ArgumentCompleter -Native -CommandName @(
    'vp', 'vp.exe', 'vp.cmd', 'vp.bat', 'vp.ps1',
    'vpr', 'vpr.exe', 'vpr.cmd', 'vpr.bat', 'vpr.ps1',
    'vpx', 'vpx.exe', 'vpx.cmd', 'vpx.bat', 'vpx.ps1'
) -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)
    $vpExe = '__VP_EXE__'
    if (-not [IO.File]::Exists($vpExe)) { return }
    $previous = $env:VP_COMPLETE, $env:_VP_COMPLETE_INDEX, $env:_VP_PWSH_RAW_CUR, $global:LASTEXITCODE
    try {
        $words = @()
        $current = ''
        foreach ($element in $commandAst.CommandElements) {
            $extent = $element.Extent
            if ($extent.StartOffset -ge $cursorPosition) { break }
            if ($extent.EndOffset -ge $cursorPosition) {
                $current = $extent.Text.Substring(0, $cursorPosition - $extent.StartOffset)
                break
            }
            $words += $extent.Text
        }
        $env:VP_COMPLETE = 'powershell'
        $env:_VP_COMPLETE_INDEX = "$($words.Count)"
        $env:_VP_PWSH_RAW_CUR = $current
        $words += $current
        & $vpExe -- @words 2>$null | ForEach-Object {
            $row = $_ | ConvertFrom-Json
            [System.Management.Automation.CompletionResult]::new($row.text, $row.label, $row.kind, $row.help)
        }
    } catch {
        # The installation can disappear between the file check and invocation.
    } finally {
        $env:VP_COMPLETE, $env:_VP_COMPLETE_INDEX, $env:_VP_PWSH_RAW_CUR, $global:LASTEXITCODE = $previous
    }
}
