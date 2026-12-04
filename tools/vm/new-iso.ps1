# Создаёт ISO из папки средствами Windows (IMAPI2), без ADK.
param([Parameter(Mandatory)][string]$SourceDir, [Parameter(Mandatory)][string]$IsoPath)
$ErrorActionPreference = 'Stop'
$fsi = New-Object -ComObject IMAPI2FS.MsftFileSystemImage
$fsi.FileSystemsToCreate = 3   # ISO9660 + Joliet
$fsi.VolumeName = 'ANSWER'
$fsi.Root.AddTree($SourceDir, $false)
$img = $fsi.CreateResultImage()
$stream = $img.ImageStream
if (-not ('IsoWriter' -as [type])) {
Add-Type -TypeDefinition @'
using System; using System.IO; using System.Runtime.InteropServices; using System.Runtime.InteropServices.ComTypes;
public static class IsoWriter {
  public static void Write(object comStream, string path) {
    var s = (IStream)comStream; var buf = new byte[65536]; IntPtr pRead = Marshal.AllocHGlobal(4);
    using (var f = File.Create(path)) {
      while (true) { s.Read(buf, buf.Length, pRead); int n = Marshal.ReadInt32(pRead); if (n == 0) break; f.Write(buf, 0, n); }
    }
    Marshal.FreeHGlobal(pRead);
  }
}
'@
}
[IsoWriter]::Write($stream, $IsoPath)
