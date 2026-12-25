//! Where the files are that were dropped on the page or picked in it. A page is given what
//! is in a file but not its path; WebView2 tells it to the program around the page. So a
//! recording is used where it is, however large, and never copied through the page.
//!
//! The page posts `files:<n>` with the files, and is answered by `window.files(n, paths)`.

use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2File, ICoreWebView2WebMessageReceivedEventArgs,
    ICoreWebView2WebMessageReceivedEventArgs2,
};
use webview2_com::{WebMessageReceivedEventHandler, take_pwstr};
use windows_core::{Interface, PWSTR, Result};

pub fn tell_paths(window: &WebviewWindow) -> tauri::Result<()> {
    let page = window.clone();
    window.with_webview(move |view| {
        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some((n, paths)) = args.and_then(|a| asked(&a).ok().flatten()) {
                let paths = serde_json::json!(paths);
                let _ = page.eval(format!("window.files({n}, {paths})"));
            }
            Ok(())
        }));
        let mut token = 0;
        // SAFETY: calls into the WebView of this window, on its own thread.
        let added = unsafe {
            view.controller()
                .CoreWebView2()
                .and_then(|core| core.add_WebMessageReceived(&handler, &raw mut token))
        };
        if let Err(e) = added {
            tracing::warn!("files dropped on the page cannot be told: {e}");
        }
    })
}

/// The number and the paths of a message about files; none for any other message.
fn asked(args: &ICoreWebView2WebMessageReceivedEventArgs) -> Result<Option<(u32, Vec<String>)>> {
    // SAFETY: every pointer given is to a local, and what comes back is owned by us.
    unsafe {
        let mut text = PWSTR::null();
        args.TryGetWebMessageAsString(&raw mut text)?;
        let text = take_pwstr(text);
        let Some(n) = text.strip_prefix("files:").and_then(|n| n.parse().ok()) else {
            return Ok(None);
        };
        let files = args
            .cast::<ICoreWebView2WebMessageReceivedEventArgs2>()?
            .AdditionalObjects()?;
        let mut count = 0;
        files.Count(&raw mut count)?;
        let mut paths = Vec::new();
        for i in 0..count {
            let file = files.GetValueAtIndex(i)?.cast::<ICoreWebView2File>()?;
            let mut path = PWSTR::null();
            file.Path(&raw mut path)?;
            paths.push(take_pwstr(path));
        }
        Ok(Some((n, paths)))
    }
}
