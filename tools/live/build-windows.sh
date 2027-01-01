set -eux
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml | tr -d '\r')
cargo build --release --locked -p orbitdesk-desktop
cargo build --release --locked -p orbitdeskd
mkdir -p prog/dist
cp target/release/orbitdesk.exe target/release/orbitdeskd.exe prog/
echo "$version" > prog/version
cargo xtask windows-installer "$version" target/release/orbitdesk.exe prog/dist
cp "$(find target -name xtask.exe -path '*debug*' | head -1)" prog/
ls -lR prog
