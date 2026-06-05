# nix-ncdu demo — render with:
#   nix run nixpkgs#vhs -- demo/nix-ncdu.tape
# Run from the repo root after `nix build` (uses ./result/bin/nix-ncdu).

Output demo/nix-ncdu.gif

Set Shell bash
Set FontSize 14
Set Width 1200
Set Height 700
Set Padding 10
Set Framerate 24
Set WaitTimeout 60s

# Put the built binary on PATH off-camera so the command reads as `nix-ncdu`.
Hide
Type "export PATH=$PWD/result/bin:$PATH"
Enter
Type "clear"
Enter
Show

Type "nix-ncdu"
Sleep 500ms
Enter

# Brief look at the store scan, then finish loading off-camera.
Sleep 2500ms
Hide
Wait+Screen /NAR closure size/
Show
Sleep 2s

# Browse the derivation index (groups by name, largest closures first).
Down@250ms 5
Sleep 1200ms

# Drill into a group to see its derivations...
Enter
Sleep 1500ms

# ...and into a derivation to see what it references.
Enter
Sleep 1800ms

# Back up to the index.
Type "h"
Sleep 700ms
Type "h"
Sleep 1s

# Sort by name, then back to size.
Type "n"
Sleep 1300ms
Type "s"
Sleep 1200ms

# Toggle the relative size bar off and on.
Type "g"
Sleep 1000ms
Type "g"
Sleep 700ms

# Help overlay.
Type "?"
Sleep 2s
Type "?"
Sleep 500ms

# Quit.
Type "q"
Sleep 500ms
