mkdir -p out
sw_vers; whoami; id; csrutil status; uname -m; sysctl -n hw.memsize hw.ncpu
launchctl managername; launchctl print "gui/$(id -u)" | head -12
system_profiler SPDisplaysDataType SPAudioDataType
screencapture -x out/screen.png; sips -g pixelWidth -g pixelHeight out/screen.png
osascript -e 'tell application "System Events" to get name of every process whose visible is true'
for db in "/Library/Application Support/com.apple.TCC/TCC.db" "$HOME/Library/Application Support/com.apple.TCC/TCC.db"; do
  echo "== $db"; sudo sqlite3 "$db" "select service, client, client_type, auth_value from access" | head -60; sudo sqlite3 "$db" ".schema access"
done
which brew cliclick ffmpeg python3 node cargo; python3 --version; python3 -c 'import Quartz; print("Quartz ok")'
pmset -g | head; ls /Applications | head -40; defaults read com.apple.universalaccess 2>&1 | head
