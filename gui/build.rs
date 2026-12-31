// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

// Windows: put the Nember coin icon and the version details into the .exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/nember.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // No build time in the .exe: the same code gives the same file, so anybody can compare.
        println!("cargo:rustc-link-arg-bins=-Wl,--no-insert-timestamp");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/nember.ico")
            .set("ProductName", "Nember Miner")
            .set("FileDescription", "Nember Miner (graphical launcher for nember-miner)")
            .set("CompanyName", "Nember developers")
            .set("LegalCopyright", "Copyright (c) 2026 Nember developers. MIT license.")
            .set("OriginalFilename", "Nember Miner GUI.exe");
        if let Err(e) = res.compile() {
            panic!("could not add the Windows resources: {e}");
        }
    }
}
