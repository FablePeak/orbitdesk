set -eux
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
cargo build --release --locked -p orbitdesk-desktop -p orbitdeskd
mkdir -p prog/dist
cp target/release/orbitdesk target/release/orbitdeskd prog/
echo "$version" > prog/version
cargo xtask deb "$version" target/release/orbitdesk prog/dist
curl -fsSL -o appimagetool https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x appimagetool
APPIMAGETOOL=$PWD/appimagetool APPIMAGE_EXTRACT_AND_RUN=1 cargo xtask appimage "$version" target/release/orbitdesk prog/dist
rm appimagetool
tar czf "prog/dist/orbitdesk-$version-linux-x86_64.tar.gz" -C target/release orbitdesk
ls -lR prog
