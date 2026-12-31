# What only this app has, for try.ps1. $theirs is the folder of the copy from GitHub, and $own the one that belongs to the package.

function Shots { @(Get-ChildItem ([Environment]::GetFolderPath('MyPictures')) -Recurse -File -Include *.png, *.jpg -ErrorAction Ignore) }

function First {
    Check 'a shot of the screen can be taken' (Press 'Screen')
    Start-Sleep 3
    Photo '1 a shot'
    Shots | ForEach-Object { Write-Host "    $($_.FullName)  $($_.Length)" }
    Check 'and is in Pictures, where others find it' ((Shots).Count -ge 1)
}

function Before { Set-Content "$theirs\settings.json" '{"delay": 0, "lens": false}' -NoNewline }

function OpenSettings { Check 'opens the settings' (Press 'Settings') }

function Change { }

function After {
    Check 'the shot from the first time is still there' ((Shots).Count -ge 1)
    Check 'and the setting from before' ((Get-Content "$theirs\settings.json" -Raw) -match '"lens": ?false')
}
