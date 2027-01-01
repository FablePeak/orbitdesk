set -eux
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
t=aarch64-apple-darwin
cargo build --release --locked -p orbitdesk-desktop --target $t
cargo build --release --locked -p orbitdeskd --target $t
mkdir -p prog/dist
cp target/$t/release/orbitdeskd prog/
echo "$version" > prog/version
app=prog/dist/Orbitdesk.app/Contents
mkdir -p $app/MacOS $app/Resources
cp target/$t/release/orbitdesk $app/MacOS/orbitdesk
sed "s/APP_VERSION/$version/g" packaging/macos/Info.plist > $app/Info.plist
cp crates/orbitdesk/assets/fonts/bevietnampro/OFL.txt $app/Resources/BeVietnamPro-OFL.txt
cd prog/dist
ditto -c -k --keepParent Orbitdesk.app orbitdesk-$version-macos-aarch64.zip
mkdir dmg; mv Orbitdesk.app dmg/; ln -s /Applications dmg/Applications
hdiutil create -volname "Orbitdesk $version" -srcfolder dmg -ov -format UDZO orbitdesk-$version-macos-aarch64.dmg
rm -rf dmg
ls -lR ..
