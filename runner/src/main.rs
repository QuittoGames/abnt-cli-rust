use std::env;
use std::process::ExitCode;

mod service;
mod templates;
mod ui;
mod utils;

mod errors {
    pub(crate) const QUARTO_NOT_FOUND: &str =
        "Quarto not found in PATH. Install it: https://quarto.org/docs/get-started/";
    pub(crate) const QUARTO_RENDER_CLEAR_FAILED: &str =
        "Failed to clear Quarto cache (quarto render --clear)";
    pub(crate) const QUARTO_RENDER_FAILED: &str = "Failed to render document with Quarto";
    pub(crate) const TEMPLATE_NOT_FOUND: &str =
        "Template not found. Set ABNT_TEMPLATE or add a template with 'abnt template add'.";
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    let system_path = match args.get(1) {
        Some(path) => path.clone(),
        None => {
            eprintln!(
                "[ERROR] missing system PATH argument (this binary is meant to be called via abnt.bat/abnt.sh)"
            );
            return ExitCode::from(1);
        }
    };

    let rest: Vec<String> = args.iter().skip(2).cloned().collect();
    service::cli::run(&system_path, &rest)
}
