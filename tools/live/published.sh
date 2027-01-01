# As released.sh, but with the files of a public release as anyone gets them: no token, from the release's page. $1: the version, $2: the processor.
set -eux
v=$1 arch=$2
at=https://github.com/FablePeak/orbitdesk/releases/download/v$v
mkdir -p released
for f in orbitdesk-$v-macos-$arch.zip orbitdesk-$v-macos-$arch.dmg SHA256SUMS.txt; do
  curl -fsSL --retry 3 -o released/$f $at/$f
done
(cd released && grep " [*]\{0,1\}orbitdesk-$v-macos-$arch\." SHA256SUMS.txt | tee /dev/stderr | shasum -a 256 -c -)
bash tools/live/released.sh
