# Drags files onto a program's window with the real mouse: drag.ps1 <process id> <file> [more files]
# Does nothing when somebody used the mouse or keyboard in the last 30 seconds.
param([int]$id, [Parameter(ValueFromRemainingArguments)][string[]]$files)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing @'
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms;
public class Drag : Form {
 [StructLayout(LayoutKind.Sequential)] struct L{public uint s,t;} public struct R{public int l,t,r,b;}
 [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref L l); [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
 [DllImport("user32.dll")] static extern void mouse_event(uint f,int x,int y,uint d,UIntPtr e); [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out R r); [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int c,uint f);
 public static double Idle(){var l=new L();l.s=8;GetLastInputInfo(ref l);return unchecked((uint)Environment.TickCount-l.t)/1000.0;}
 public string Said="no drag began";
 public Drag(IntPtr to,string[] files){
  TopMost=true;FormBorderStyle=FormBorderStyle.None;StartPosition=FormStartPosition.Manual;Bounds=new Rectangle(10,10,120,60);BackColor=Color.Orange;ShowInTaskbar=false;
  MouseDown+=(s,e)=>{Said="effect "+DoDragDrop(new DataObject(DataFormats.FileDrop,files),DragDropEffects.Copy|DragDropEffects.Move|DragDropEffects.Link);BeginInvoke((Action)Close);};
  Shown+=(s,e)=>new Thread(()=>{var old=Cursor.Position;SetWindowPos(to,(IntPtr)(-1),200,120,0,0,0x11);Thread.Sleep(400);R r;GetWindowRect(to,out r);int x=(r.l+r.r)/2,y=(r.t+r.b)/2;
   SetCursorPos(60,40);Thread.Sleep(200);mouse_event(2,0,0,0,UIntPtr.Zero);for(int i=1;i<=25;i++){Thread.Sleep(30);SetCursorPos(60+(x-60)*i/25,40+(y-40)*i/25);mouse_event(1,0,0,0,UIntPtr.Zero);}
   Thread.Sleep(400);mouse_event(4,0,0,0,UIntPtr.Zero);Thread.Sleep(300);SetWindowPos(to,(IntPtr)(-2),0,0,0,0,0x13);SetCursorPos(old.X,old.Y);Thread.Sleep(1500);try{BeginInvoke((Action)Close);}catch{}}){IsBackground=true}.Start();}
}
'@
[void][Drag]::SetProcessDPIAware(); $idle = [Drag]::Idle(); if ($idle -lt 30) { "busy: used $([int]$idle) s ago"; exit 2 }
$f = New-Object Drag((Get-Process -Id $id).MainWindowHandle, $files); [Windows.Forms.Application]::Run($f); $f.Said
