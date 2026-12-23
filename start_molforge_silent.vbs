' Silent Windows launcher for MolForge Studio (zero black console window)
Set fso = CreateObject("Scripting.FileSystemObject")
Set sh = CreateObject("WScript.Shell")
repoDir = fso.GetParentFolderName(WScript.ScriptFullName)
serverExe = repoDir & "\molforge-core\target\release\molforge-server.exe"
If fso.FileExists(serverExe) Then
  sh.Run Chr(34) & serverExe & Chr(34), 0, False
End If
WScript.Sleep 600
appExe = repoDir & "\desktop\release\win-unpacked\MolForge Studio.exe"
If fso.FileExists(appExe) Then
  sh.Run Chr(34) & appExe & Chr(34), 1, False
End If
