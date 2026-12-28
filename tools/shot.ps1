# A picture of a program's window as it is on the screen, video included: shot.ps1 <process id> <png> [w h]
param($id,$png,$w=0,$h=0)
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class W { public struct R{public int l,t,r,b;}
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int c,uint f);
[DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h,int a,out R r,int s); }
'@
[void][W]::SetProcessDPIAware(); $h0=(Get-Process -Id $id).MainWindowHandle
[void][W]::SetWindowPos($h0,[IntPtr](-1),0,0,0,0,0x13); Start-Sleep -Milliseconds 250
$r=New-Object W+R; [void][W]::DwmGetWindowAttribute($h0,9,[ref]$r,16)
$b=New-Object Drawing.Bitmap ($r.r-$r.l),($r.b-$r.t); $g=[Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($r.l,$r.t,0,0,$b.Size); $b.Save($png)
[void][W]::SetWindowPos($h0,[IntPtr](-2),0,0,0,0,0x13); "$($b.Width)x$($b.Height)"
