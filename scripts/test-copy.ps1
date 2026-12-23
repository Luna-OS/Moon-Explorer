# Makes a copy to try out of a finished build: a portable folder with settings of its own, beside an installed Moon Explorer, with the menu
# outside Moon Explorer on and its log on. The CI offers it with every pull request (the artifact moon-explorer-test-x64).
param([Parameter(Mandatory)][string]$Build, [Parameter(Mandatory)][string]$Dest)
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force "$Dest\current", "$Dest\data" | Out-Null
Copy-Item -Recurse -Force "$Build\*" "$Dest\current"
Set-Content "$Dest\.portable" ""
Set-Content "$Dest\data\log-filter.txt" "info"
Set-Content "$Dest\data\settings.toml" @"
auto_update = false
run_in_background = true
background_offered = true
directlook_enabled = false
search_index = false
name_index = false
star_asked = true
tips_off = true

[menu]
outside = true
"@
Set-Content "$Dest\Start Moon Explorer Test.cmd" @"
@echo off
if not exist "%~dp0current\moon-explorer.exe" goto packed
start "" "%~dp0current\moon-explorer.exe"
exit /b
:packed
echo.
echo  This is still inside the ZIP. Extract the whole ZIP first (right-click, "Extract All..."),
echo  then start this file in the extracted folder.
echo.
pause
"@
