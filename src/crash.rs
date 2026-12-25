use std::cell::RefCell;
use std::fmt;
use std::panic::{self, AssertUnwindSafe, PanicHookInfo};
use std::process;
use std::thread;

const REPORT_PAGE: &str = "github.com/idrmn/unity-font-kit/issues";

thread_local! {
    static LAST: RefCell<Option<String>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug)]
pub struct Crash {
    details: String,
}

impl fmt::Display for Crash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "internal error in ufk, {}", self.details)
    }
}

impl std::error::Error for Crash {}

pub fn catch<T>(work: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    LAST.take();
    panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        let details = LAST.take().unwrap_or_else(|| "no details".to_string());
        Err(Crash { details }.into())
    })
}

#[must_use]
pub fn describe(error: &anyhow::Error) -> String {
    error
        .downcast_ref::<Crash>()
        .map_or_else(|| format!("{error:#}"), |crash| explain(&crash.details))
}

pub fn install_hook() {
    let window = thread::current().id();
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let details = summarize(info);
        if thread::current().id() != window {
            LAST.set(Some(details));
        } else if cfg!(debug_assertions) {
            default_hook(info);
        } else {
            let _ = thread::spawn(move || show(&details)).join();
            process::exit(1);
        }
    }));
}

fn show(details: &str) {
    rfd::MessageDialog::new()
        .set_title("ufk")
        .set_description(explain(details))
        .set_level(rfd::MessageLevel::Error)
        .show();
}

fn explain(details: &str) -> String {
    format!(
        "Something went wrong inside ufk. This is a bug in ufk, not in your game.\n\
         Please report it: {REPORT_PAGE}\n\
         Details: ufk {}, {details}",
        env!("CARGO_PKG_VERSION")
    )
}

fn summarize(info: &PanicHookInfo) -> String {
    let message = info.payload_as_str().unwrap_or("no message");
    let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
    info.location().map_or_else(
        || message.clone(),
        |place| format!("{}:{}, {message}", shorten(place.file()), place.line()),
    )
}

fn shorten(file: &str) -> String {
    let file = file.replace('\\', "/");
    if let Some((_, inside)) = file.split_once("/registry/src/") {
        return inside
            .split_once('/')
            .map_or(inside, |(_, path)| path)
            .to_string();
    }
    match file.split_once("/library/") {
        Some((_, path)) => format!("library/{path}"),
        None => file,
    }
}
