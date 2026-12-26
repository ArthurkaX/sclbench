//! The icons into s7daemon.exe as resources (`res/s7daemon.rc`): the exe's in Explorer, the tray's
//! (loaded by `s7daemon::desktop::win` from the exe's module). Built for Windows only; a Windows
//! build without a resource compiler (windres, rc.exe) warns and the tray falls back to the
//! system's application icon.

fn main() {
    println!("cargo:rerun-if-changed=res/s7daemon.rc");
    println!("cargo:rerun-if-changed=res/s7daemon.ico");
    println!("cargo:rerun-if-changed=res/s7daemon-busy.ico");
    let result = embed_resource::compile("res/s7daemon.rc", embed_resource::NONE);
    match result {
        embed_resource::CompilationResult::NotWindows | embed_resource::CompilationResult::Ok => {}
        other => println!("cargo:warning=s7daemon.exe built without its icons: {other}"),
    }
}
