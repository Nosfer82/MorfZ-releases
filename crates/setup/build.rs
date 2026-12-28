use std::{env, fs, path::Path};
fn main() {
    // Made by package.ps1; without it this builds, but only to say that it is empty.
    println!("cargo:rerun-if-env-changed=MORFZ_PAYLOAD");
    let from = env::var("MORFZ_PAYLOAD").unwrap_or("../../target/payload.zip".into());
    println!("cargo:rerun-if-changed={from}");
    println!("cargo:rerun-if-changed=build.rs");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("payload.zip"), fs::read(from).unwrap_or_default()).unwrap();
    let mut r = tauri_winres::WindowsResource::new();
    r.set_icon("../app/icons/icon.ico").set("ProductName", "MorfZ").set("FileDescription", "MorfZ setup");
    // Without this line Windows would take the word "setup" for a reason to ask for administrator rights.
    r.set_manifest(r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo></assembly>"#);
    r.compile().unwrap();
}
