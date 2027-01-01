mkdir -p out
lsb_release -a; id; nproc; free -m | head -2; systemctl --user status 2>&1 | head -5; loginctl list-sessions; echo "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR"; ls -ld /run/user/*
sudo apt-get update -qq
apt-cache policy xserver-xorg-video-dummy xserver-xorg-core pulseaudio pipewire-pulse xvfb xdotool xclip openbox mutter gnome-shell lightdm slock cups-daemon light-locker xdg-utils | grep -A2 '^[a-z]' | grep -v Installed
which python3 Xvfb google-chrome firefox node docker ffmpeg import xdotool
