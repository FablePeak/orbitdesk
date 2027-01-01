# What a throwaway Linux machine has for measuring: delay and loss on the loopback, a made-up camera.
uname -r; nproc; free -g | head -2; df -h /dev/shm / /mnt | cat
sudo modprobe sch_netem; echo "netem module: $?"
sudo tc qdisc add dev lo root netem delay 25ms loss 1% limit 20000; echo "netem: $?"
ping -c 20 -i 0.05 127.0.0.1 | tail -3
sudo tc qdisc del dev lo root
sudo apt-get update -qq
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends linux-modules-extra-azure 2>&1 | tail -2
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends linux-headers-$(uname -r) v4l2loopback-dkms v4l2loopback-utils 2>&1 | tail -4
sudo modprobe v4l2loopback; echo "camera module: $?"; ls -l /dev/video*
find /lib/modules/$(uname -r) -name 'sch_netem*' -o -name 'v4l2loopback*' -o -name 'snd-aloop*' -o -name 'videodev*' | head
true
