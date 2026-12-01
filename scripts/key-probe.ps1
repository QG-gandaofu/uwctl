# A bare WinForms window that writes down every key it receives (probe for
# "does a key reach a window at all on this machine"). Closes by itself.
param([Parameter(Mandatory = $true)][string]$Out, [int]$Seconds = 7)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = [Windows.Forms.Form]::new()
$f.Text = "key probe"
$f.Width = 300; $f.Height = 150
$f.KeyPreview = $true
$f.TopMost = $true
$f.StartPosition = "CenterScreen"
$f.Add_KeyDown({ param($s, $e) [IO.File]::AppendAllText($Out, ("down 0x{0:X2}" -f [int]$e.KeyCode) + [Environment]::NewLine) })
$f.Add_KeyPress({ param($s, $e) [IO.File]::AppendAllText($Out, ("press '{0}'" -f $e.KeyChar) + [Environment]::NewLine) })
$t = [Windows.Forms.Timer]::new()
$t.Interval = $Seconds * 1000
$t.Add_Tick({ $f.Close() })
$f.Add_Shown({ $f.Activate(); $t.Start() })
[void]$f.ShowDialog()
