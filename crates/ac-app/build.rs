fn main() {
    // The page is built by `pnpm run build` in app/. Without it the crate still compiles, so
    // lints and tests need no Node; the window then says what is missing.
    let dist = std::path::Path::new("../../app/dist");
    if !dist.join("index.html").is_file() {
        std::fs::create_dir_all(dist).expect("app/dist");
        std::fs::write(
            dist.join("index.html"),
            "<!doctype html><title>aftercast</title>The page is not built: run pnpm install and pnpm run build in app/.",
        )
        .expect("app/dist/index.html");
    }
    tauri_build::build();
}
