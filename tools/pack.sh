#!/bin/sh
# Builds dist/MorfZ-portable with its zip, and dist/MorfZ-Setup.exe. The engines (see README) lie in ./engines and are not in git.
set -e; cd "$(dirname "$0")/.."; root=$(pwd -W 2>/dev/null || pwd); cp tools/policy.xml engines/policy.xml; D=dist/MorfZ-portable T=target/pack; cargo build --release -p morfz
rm -rf $D $T; mkdir -p $D $T; cp target/release/morfz.exe $D/MorfZ.exe; cp -r engines $D/; cp LICENSE $D/GPL.txt; cp docs/Licences.txt $D/; node tools/manual.mjs $D/Manual.html
echo "MorfZ keeps its settings in the data folder here while this file exists." > $D/portable
zip() { python -I -c "import sys,zipfile,os
z=zipfile.ZipFile(sys.argv[1],'w',zipfile.ZIP_STORED if sys.argv[4:] else zipfile.ZIP_DEFLATED,compresslevel=9)
for r,_,fs in os.walk(sys.argv[2]):
    for f in sorted(fs): p=os.path.join(r,f); z.write(p,sys.argv[3]+os.path.relpath(p,sys.argv[2]))
z.close()" "$@"; }
# The engines are packed once more only when they have changed.
sum=$(cd engines && find . -type f | sort | xargs -d '\n' sha256sum | sha256sum | cut -c1-16); [ -f target/engines-$sum.zip ] || { rm -f target/engines-*.zip; zip target/engines-$sum.zip engines ""; }
zip dist/MorfZ-portable.zip $D MorfZ-portable/ &
mkdir $T/in; cp $D/MorfZ.exe $D/GPL.txt $D/Licences.txt $D/Manual.html $T/in/; cp target/engines-$sum.zip $T/in/engines.zip; zip $T/payload.zip $T/in "" stored
MORFZ_PAYLOAD="$root/$T/payload.zip" RUSTFLAGS="-C target-feature=+crt-static" cargo build --release -p morfz-setup --target-dir target/setup; cp target/setup/release/morfz-setup.exe dist/MorfZ-Setup.exe; wait; ls -la dist
