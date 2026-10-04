[CmdletBinding()]
param([Parameter(Mandatory)][string]$Root, [Parameter(Mandatory)][string]$Workspace)
$ErrorActionPreference = 'Stop'
if (-not ('LauncherPayloadPrivacy' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Text;
public static class LauncherPayloadPrivacy {
    public static bool ContainsPath(string file, string[] values) {
        byte[][] needles = new byte[values.Length * 2][];
        int overlap = 0;
        for (int i = 0; i < values.Length; i++) {
            needles[i*2] = Encoding.UTF8.GetBytes(values[i]);
            needles[i*2+1] = Encoding.Unicode.GetBytes(values[i]);
            overlap = Math.Max(overlap, needles[i*2+1].Length);
        }
        byte[] buffer = new byte[1024*1024 + overlap];
        using (FileStream stream = File.OpenRead(file)) {
            int kept = 0, read;
            while ((read = stream.Read(buffer, kept, buffer.Length-kept)) > 0) {
                int total = kept + read;
                foreach (byte[] needle in needles)
                    if (System.MemoryExtensions.IndexOf<byte>(new ReadOnlySpan<byte>(buffer,0,total), needle) >= 0) return true;
                kept = Math.Min(overlap, total);
                Buffer.BlockCopy(buffer, total-kept, buffer, 0, kept);
            }
        }
        return false;
    }
}
'@
}
$paths = @($env:USERPROFILE, [IO.Path]::GetFullPath($Workspace)) | ForEach-Object { $_; $_.Replace('\','/'); $_.Replace('\','\\') } | Sort-Object -Unique
$count = 0
Get-ChildItem -LiteralPath $Root -File -Recurse | ForEach-Object {
    if ([LauncherPayloadPrivacy]::ContainsPath($_.FullName, [string[]]$paths)) { throw "Personal build path in payload file: $($_.Name). Rebuild in a generic directory before sharing." }
    $count++
}
Write-Output "Personal build-path audit passed for $count payload files."
