# What the windows given tell UI Automation: every element's kind, name, id, text and place, as JSON.
param([string]$Windows, [string]$Out)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$V = [System.Windows.Automation.ValuePattern]
$c = New-Object System.Windows.Automation.CacheRequest
$c.TreeScope = [System.Windows.Automation.TreeScope]::Subtree
$c.TreeFilter = [System.Windows.Automation.Automation]::RawViewCondition
foreach ($p in @($A::NameProperty, $A::AutomationIdProperty, $A::ControlTypeProperty, $A::HelpTextProperty, $A::BoundingRectangleProperty, $A::IsOffscreenProperty, $V::ValueProperty)) { $c.Add($p) }
$r = New-Object System.Collections.ArrayList
function Walk($e, $depth, $h) {
  $b = $e.Cached.BoundingRectangle
  $v = $e.GetCachedPropertyValue($V::ValueProperty, $true)
  if ($v -isnot [string]) { $v = $null }
  $at = if ($b.IsEmpty) { 0, 0, 0, 0 } else { [int]$b.X, [int]$b.Y, [int]$b.Width, [int]$b.Height }
  [void]$r.Add(@{ win = $h; depth = $depth; kind = $e.Cached.ControlType.ProgrammaticName.Replace('ControlType.', ''); name = $e.Cached.Name; id = $e.Cached.AutomationId; help = $e.Cached.HelpText; value = $v; at = $at; off = $e.Cached.IsOffscreen })
  foreach ($k in $e.CachedChildren) { Walk $k ($depth + 1) $h }
}
foreach ($h in $Windows.Split(',')) {
  $on = $c.Activate()
  try { $root = $A::FromHandle([IntPtr][int64]$h) } catch { continue } finally { $on.Dispose() }
  Walk $root 0 ([int64]$h)
}
[IO.File]::WriteAllText($Out, (ConvertTo-Json -Compress -Depth 4 -InputObject @($r)), (New-Object Text.UTF8Encoding $false))
