# An X server with several outputs and real input devices.
mkdir -p out; set -x
sudo apt-get update -qq
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends xserver-xorg-core xserver-xorg-video-dummy xserver-xorg-input-libinput xinput x11-xserver-utils x11-utils python3-evdev python3-xlib linux-modules-extra-$(uname -r) openbox xdotool 2>&1 | tail -3
uname -r; sudo modprobe uinput; ls -l /dev/uinput /dev/input; sudo modprobe snd-dummy; sudo modprobe snd-aloop; cat /proc/asound/cards
sudo chmod 666 /dev/uinput
cat > /tmp/dummy.conf <<'X'
Section "Device"
  Identifier "d"
  Driver "dummy"
  VideoRam 256000
EndSection
Section "Monitor"
  Identifier "m"
  HorizSync 5.0-1000.0
  VertRefresh 5.0-200.0
EndSection
Section "Screen"
  Identifier "s"
  Device "d"
  Monitor "m"
  DefaultDepth 24
  SubSection "Display"
    Depth 24
    Virtual 4096 2400
    Modes "1920x1080" "1600x900" "1280x1024" "1280x720" "1024x768"
  EndSubSection
EndSection
X
sudo cp /tmp/dummy.conf /etc/X11/dummy.conf
cat > /tmp/dev.py <<'X'
import evdev, time
from evdev import ecodes as e
k = evdev.UInput({e.EV_KEY: list(range(1, 120))}, name="Live keyboard")
m = evdev.UInput({e.EV_KEY: [e.BTN_LEFT, e.BTN_RIGHT], e.EV_REL: [e.REL_X, e.REL_Y]}, name="Live mouse")
time.sleep(25)
for i in range(10): m.write(e.EV_REL, e.REL_X, 20); m.write(e.EV_REL, e.REL_Y, 10); m.syn(); time.sleep(.05)
time.sleep(5)
X
python3 /tmp/dev.py & 
sleep 2; ls -l /dev/input
sudo Xorg :10 -config dummy.conf -noreset -nolisten tcp vt7 > out/xorg.out 2>&1 &
sleep 5
export DISPLAY=:10
xrandr --verbose | head -60; xinput list; xdpyinfo | grep -i -A3 'dimensions\|randr\|composite'
xrandr --listmonitors
xrandr --output DUMMY1 --mode 1280x720 --right-of DUMMY0; xrandr | grep -v '^   '
for o in 1 2; do xrandr --addmode DUMMY$o 1280x720; done
xrandr --newmode 1000x700 50 1000 1040 1080 1120 700 703 706 740; xrandr --addmode DUMMY1 1000x700; xrandr --output DUMMY1 --mode 1000x700 --pos 1920x200; xrandr | head -40
xdotool getmouselocation; sleep 20; xdotool getmouselocation
sudo cat /var/log/Xorg.10.log | tail -60
pkg-config --modversion xorg-server; true
