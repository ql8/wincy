$ErrorActionPreference = 'Stop'

$signature = @'
using System;
using System.Runtime.InteropServices;
public class Win32 {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
}
'@
Add-Type -TypeDefinition $signature -Language CSharp

function Send-Paste {
  Start-Sleep -Milliseconds 40
  [Win32]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)   # Ctrl down
  [Win32]::keybd_event(0x56, 0, 0, [UIntPtr]::Zero)   # V down
  [Win32]::keybd_event(0x56, 0, 2, [UIntPtr]::Zero)   # V up
  [Win32]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)   # Ctrl up
}

$out = [Console]::Out
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $line = $line.Trim()
  if ($line.Length -eq 0) { continue }
  try {
    $parts = $line -split ' ', 2
    switch ($parts[0].ToUpperInvariant()) {
      'FG' {
        $out.WriteLine([Win32]::GetForegroundWindow().ToInt64())
      }
      'PASTE' {
        $hwnd = [IntPtr]::new([int64]$parts[1])
        if ($hwnd -ne [IntPtr]::Zero) {
          # 最大化 / 全屏窗口不能用 SW_RESTORE，否则会被还原成普通尺寸
          if ([Win32]::IsIconic($hwnd)) { [Win32]::ShowWindow($hwnd, 9) | Out-Null }
          $targetPid = 0
          $targetThread = [Win32]::GetWindowThreadProcessId($hwnd, [ref]$targetPid)
          $currentThread = [Win32]::GetCurrentThreadId()
          $attached = ($targetThread -ne 0) -and ($targetThread -ne $currentThread) -and [Win32]::AttachThreadInput($currentThread, $targetThread, $true)
          [Win32]::SetForegroundWindow($hwnd) | Out-Null
          if ($attached) { [Win32]::AttachThreadInput($currentThread, $targetThread, $false) | Out-Null }
        }
        Send-Paste
        $out.WriteLine('ok')
      }
      default {
        $out.WriteLine('err unknown command')
      }
    }
  } catch {
    $out.WriteLine('err ' + $_.Exception.Message)
  }
  $out.Flush()
}
