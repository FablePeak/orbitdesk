# prog/ out of the packages that release.yml made (released/), with the server built here: the checks then run with the files people get.
set -eux
cargo build --release --locked -p orbitdeskd
mkdir -p prog/dist
cp target/release/orbitdeskd prog/
sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml > prog/version
find released \( -name '*.zip' -o -name '*.dmg' \) -exec cp {} prog/dist/ \;
ls -lR prog released
