// src-tauri/src/pdf_ocr_helper.rs
//
// Out-of-process Windows OCR for scanned PDFs. WinRT PDF rendering can take
// down its host process on malformed files, so the classifier runs this in a
// child process: `fileit.exe --pdf-ocr-helper`, one request per process, one
// JSON line in on stdin, one JSON line out on stdout.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::path::Path;

#[derive(Deserialize)]
pub struct Request {
    pub path: String,
    pub max_pages: u32,
}

#[derive(Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    pub text: String,
    pub error: Option<String>,
}

impl Response {
    fn failed(error: impl Into<String>) -> Self {
        Self { ok: false, text: String::new(), error: Some(error.into()) }
    }
}

pub fn run() -> ! {
    let mut line = String::new();
    let response = match std::io::stdin().lock().read_line(&mut line) {
        Ok(_) => match serde_json::from_str::<Request>(&line) {
            Ok(request) => ocr_pdf(&request),
            Err(e) => Response::failed(format!("bad request: {e}")),
        },
        Err(e) => Response::failed(format!("stdin: {e}")),
    };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", serde_json::to_string(&response).unwrap_or_default());
    let _ = out.flush();
    std::process::exit(0)
}

fn ocr_pdf(request: &Request) -> Response {
    #[cfg(debug_assertions)]
    match std::env::var("FILEIT_PDF_OCR_INJECT").as_deref() {
        Ok("crash") => std::process::abort(),
        Ok("hang") => loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        },
        Ok("garbage") => {
            println!("not json");
            std::process::exit(0)
        }
        _ => {}
    }

    match crate::classifier::pdf_windows_ocr(Path::new(&request.path), request.max_pages) {
        Ok(text) => Response { ok: true, text, error: None },
        Err(reason) => Response::failed(reason),
    }
}
