# Puts a folder at the end of the user's PATH, or takes it out. The registry is read and
# written raw: [Environment]::SetEnvironmentVariable would write out every %NAME% in it.
param([ValidateSet("add", "remove")][string]$what, [string]$dir, [string]$key = "Environment")
$ErrorActionPreference = "Stop"
$env = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($key)
$now = [string]$env.GetValue("Path", "", "DoNotExpandEnvironmentNames")
$parts = @($now -split ";" | Where-Object { $_ })
$others = @($parts | Where-Object { $_.TrimEnd("\") -ne $dir.TrimEnd("\") })
if ($what -eq "add" -and $others.Count -eq $parts.Count) { $new = $parts + $dir }
elseif ($what -eq "remove" -and $others.Count -ne $parts.Count) { $new = $others }
else { return }
$env.SetValue("Path", ($new -join ";"), "ExpandString")
